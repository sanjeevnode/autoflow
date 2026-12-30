//! One isolated browser process per workflow. Values travel over pipes only.
use super::{engine::Flags, *};
use crate::flow::{Action, Flow};
use std::{
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Instant,
};

struct Worker {
    child: Child,
    rx: mpsc::Receiver<String>,
}
impl Worker {
    fn launch() -> Result<Self> {
        let base = env::current_exe()?.parent().unwrap().join("browser");
        let mut child = Command::new(base.join("node.exe"))
            .current_dir(&base)
            .arg("worker.cjs")
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|_| "Missing browser worker. Extract the full portable archive.")?;
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self { child, rx })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        for _ in 0..30 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(50))
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub(super) fn run(f: &Flow, flags: &Flags, mut report: impl FnMut(usize, &str)) -> Result<()> {
    let plan = crate::program::compile(f)?;
    let mut worker = Worker::launch()?;
    let mut pc = 0;
    while pc < plan.len() {
        let inst = &plan[pc];
        let s = &inst.step;
        let index = inst.source;
        if s.action == Action::Else {
            pc = inst.jump;
            continue;
        }
        while flags.pause.load(std::sync::atomic::Ordering::SeqCst) {
            flags.check()?;
            thread::sleep(Duration::from_millis(50))
        }
        flags.check()?;
        report(
            index,
            &format!("Browser · {} / {} · {:?}", pc + 1, plan.len(), s.action),
        );
        let pipe = worker.child.stdin.as_mut().ok_or("Browser closed")?;
        serde_json::to_writer(&mut *pipe, s)?;
        pipe.write_all(b"\n")?;
        pipe.flush()?;
        let until =
            Instant::now() + Duration::from_secs(s.timeout as u64 + if pc == 0 { 30 } else { 2 });
        loop {
            flags.check()?;
            if Instant::now() > until {
                return Err("Browser step timed out".into());
            }
            match worker.rx.recv_timeout(Duration::from_millis(35)) {
                Ok(v) if v == "yes" => {
                    pc += 1;
                    break;
                }
                Ok(v) if v == "no" && inst.jump > pc => {
                    pc = inst.jump;
                    break;
                }
                Ok(v) => return Err(v.into()),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Browser worker stopped".into())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
    report(f.steps.len(), "Browser workflow completed");
    Ok(())
}
