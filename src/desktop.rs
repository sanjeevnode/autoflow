//! Windows control discovery. Edit values are never read by the inspector.
#[cfg(any(test, feature = "gui"))]
mod browser;
#[cfg(any(test, feature = "gui"))]
pub mod engine;
use super::*;
use std::{io::Write, thread, time::Duration};
use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, POINT},
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*},
    },
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn identity(pid: u32) -> Result<String> {
    // SAFETY: handle is closed on both success and failure. The buffer lives through the call.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let mut buf = vec![0u16; 32768];
        let mut size = buf.len() as u32;
        let query = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        CloseHandle(handle)?;
        query?;
        Ok(String::from_utf16(&buf[..size as usize])?)
    }
}

fn describe(el: &IUIAutomationElement, scope: &Target, pid: u32) -> Result<Option<Candidate>> {
    // SAFETY: elements are used within the initializing thread's COM lifetime.
    unsafe {
        if el.CurrentProcessId()? as u32 != pid || el.CurrentIsPassword()?.as_bool() {
            return Ok(None);
        }
        let role = el.CurrentControlType()?;
        let label = if role == UIA_EditControlTypeId || role == UIA_DocumentControlTypeId {
            String::new()
        } else if [
            UIA_ButtonControlTypeId,
            UIA_CheckBoxControlTypeId,
            UIA_MenuItemControlTypeId,
            UIA_RadioButtonControlTypeId,
        ]
        .contains(&role)
        {
            el.CurrentName()?.to_string()
        } else {
            return Ok(None);
        };
        let target = Target {
            role: role.0,
            automation_id: el.CurrentAutomationId()?.to_string(),
            label,
            ..scope.clone()
        };
        if target.validate().is_err() {
            return Ok(None);
        }
        let r = el.CurrentBoundingRectangle()?;
        Ok(Some(Candidate {
            target,
            rect: [r.left, r.top, r.right, r.bottom],
            enabled: el.CurrentIsEnabled()?.as_bool(),
            visible: !el.CurrentIsOffscreen()?.as_bool(),
        }))
    }
}

pub fn run(cmd: &str, path: &str) -> Result<()> {
    let mut wanted: Option<Target> = if cmd == "find" {
        Some(serde_json::from_slice(&fs::read(path)?)?)
    } else {
        None
    };
    if let Some(t) = &wanted {
        t.validate()?
    }
    eprintln!(
        "Switch to your target window now. For inspect, point at the control. Ctrl+C cancels."
    );
    for n in (1..=4).rev() {
        eprintln!("{n}");
        thread::sleep(Duration::from_secs(1))
    }
    // SAFETY: single-threaded console application. No HWND or COM object escapes this block.
    let items = unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _apt = Apartment;
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0 {
            return Err("No foreground window".into());
        }
        let root = ui.ElementFromHandle(hwnd)?;
        let scope = Target {
            version: 1,
            executable: identity(pid)?,
            window_class: root.CurrentClassName()?.to_string(),
            role: 0,
            automation_id: String::new(),
            label: String::new(),
        };
        if let Some(t) = &wanted {
            if t.executable != scope.executable || t.window_class != scope.window_class {
                return Err("Different application or window class".into());
            }
        }
        if cmd == "inspect" {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt)?;
            if GetAncestor(WindowFromPoint(pt), GA_ROOT) != hwnd {
                return Err("Pointer is outside foreground window".into());
            }
            let c = describe(&ui.ElementFromPoint(pt)?, &scope, pid)?
                .ok_or("Unsupported, protected or unidentified control")?;
            wanted = Some(c.target);
        }
        let items = collect(&ui, &root, &scope, pid)?;
        if GetForegroundWindow() != hwnd {
            return Err("Focus changed during inspection".into());
        }
        items
    };
    if let Some(target) = wanted {
        let found = locate(&target, &items)?;
        if cmd == "inspect" && !path.is_empty() {
            let data = serde_json::to_vec_pretty(&target)?;
            let mut file = fs::File::create_new(path)?;
            file.write_all(&data)?;
        }
        println!("{}", serde_json::to_string_pretty(found)?);
    } else {
        println!("{}", serde_json::to_string_pretty(&items)?);
    }
    Ok(())
}

fn collect(
    ui: &IUIAutomation,
    root: &IUIAutomationElement,
    scope: &Target,
    pid: u32,
) -> Result<Vec<Candidate>> {
    unsafe {
        let list = root.FindAll(TreeScope_Descendants, &ui.CreateTrueCondition()?)?;
        let count = list.Length()?;
        if !(0..=2000).contains(&count) {
            return Err("Window too complex for this preview".into());
        }
        let mut items = Vec::new();
        for i in 0..count {
            if let Some(c) = describe(&list.GetElement(i)?, scope, pid)? {
                items.push(c)
            }
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
    };
    use windows::Win32::Foundation::HWND;

    struct Fixture(Child);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn resolve_wpf_after_move_and_resize() -> Result<()> {
        let out = std::env::temp_dir().join(format!(
            "af-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&out)?;
        let mut fixture=Fixture(Command::new("powershell.exe").env("AUTOFLOW_TEST_DIR",&out)
            .args(["-NoProfile","-NonInteractive","-STA","-Command",
            "$env:AUTOFLOW_FIXTURE_TEST='1'; & ([scriptblock]::Create((Get-Content -Raw tests/fixture.ps1)))"])
            .stdout(Stdio::piped()).spawn()?);
        let pid = fixture.0.id();
        let stdout = fixture.0.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = tx.send(BufReader::new(stdout).read_line(&mut line).map(|_| line));
        });
        let line = rx.recv_timeout(Duration::from_secs(30))??;
        let hwnd = HWND(line.trim().parse::<isize>()? as *mut _);
        // Only move the window created by this test, never the user's foreground window.
        unsafe {
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            assert_eq!(owner, pid);
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _apt = Apartment;
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let read = || -> Result<Vec<Candidate>> {
                let root = ui.ElementFromHandle(hwnd)?;
                let scope = Target {
                    version: 1,
                    executable: identity(pid)?,
                    window_class: root.CurrentClassName()?.to_string(),
                    role: 0,
                    automation_id: String::new(),
                    label: String::new(),
                };
                collect(&ui, &root, &scope, pid)
            };
            let first = read()?;
            assert!(!first.iter().any(|c| c.target.automation_id == "Protected"));
            let save = &first
                .iter()
                .find(|c| c.target.automation_id == "SaveFile")
                .ok_or("No Save button")?
                .target;
            let edit = &first
                .iter()
                .find(|c| c.target.automation_id == "FileName")
                .ok_or("No filename field")?
                .target;
            assert!(edit.label.is_empty());
            let mut previous = locate(save, &first)?.rect;
            for (x, y, w, h) in [
                (40, 50, 520, 340),
                (160, 120, 520, 340),
                (160, 120, 650, 420),
            ] {
                MoveWindow(hwnd, x, y, w, h, true)?;
                thread::sleep(Duration::from_millis(350));
                let now = read()?;
                locate(edit, &now)?;
                let rect = locate(save, &now)?.rect;
                assert_ne!(rect, previous);
                previous = rect;
            }
            use crate::flow::{init, library, Flow};
            let root = ui.ElementFromHandle(hwnd)?;
            let mut f = Flow {
                version: 1,
                name: "WPF transfer".into(),
                steps: vec![],
            };
            for target in [edit, save] {
                let el =
                    engine::resolve(&ui, &root, target, pid, target)?.ok_or("Missing control")?;
                f.steps.push(engine::record_control(&el, target, pid)?)
            }
            let db = rusqlite::Connection::open_in_memory()?;
            init(&db)?;
            library(&db, "save", 0, Some(f))?;
            let mut saved: Flow =
                serde_json::from_value(library(&db, "list", 0, None)?["flows"][0]["flow"].clone())?;
            let flags = engine::Flags::default();
            let mut times = Vec::new();
            for i in 0..30 {
                if i >= 10 {
                    MoveWindow(
                        hwnd,
                        20 + i * 3,
                        20 + i * 2,
                        if i >= 20 { 480 + i * 4 } else { 650 },
                        if i >= 20 { 330 + i * 2 } else { 420 },
                        true,
                    )?;
                    thread::sleep(Duration::from_millis(100));
                }
                let name = format!("trial-{i}");
                let root = ui.ElementFromHandle(hwnd)?;
                saved.steps[0].value = name.clone();
                saved.validate(true)?;
                for step in &saved.steps {
                    let target = &step.target;
                    let start = std::time::Instant::now();
                    let el = engine::resolve(&ui, &root, target, pid, target)?
                        .ok_or("Target missing")?;
                    times.push(start.elapsed().as_millis());
                    engine::dispatch(&el, step, || flags.check())?;
                }
                let path = out.join(format!("{name}.txt"));
                for _ in 0..100 {
                    if fs::read_to_string(&path).ok().as_ref() == Some(&name) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(20))
                }
                assert_eq!(fs::read_to_string(&path)?, name);
                fs::remove_file(path)?;
            }
            fs::remove_dir(out)?;
            times.sort();
            println!(
                "30 verified file writes. Control lookup p95 {} ms",
                times[56]
            );
            flags.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(flags.check().is_err());
        }
        Ok(())
    }
}
