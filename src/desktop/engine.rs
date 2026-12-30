use super::*;
use crate::flow::{Action, Flow, Step};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
use windows::{
    core::{w, BSTR, HSTRING},
    Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*},
};

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}
#[derive(Clone, Default)]
pub struct Flags {
    pub stop: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    pub finish: Arc<AtomicBool>,
    pub done: Arc<AtomicBool>,
}
impl Flags {
    pub(super) fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::SeqCst) {
            return Err("Stopped by user".into());
        }
        Ok(())
    }
    pub fn monitor(&self) {
        let f = self.clone();
        thread::spawn(move || {
            let mut last = false;
            while !f.done.load(Ordering::SeqCst) {
                if down(VK_ESCAPE) {
                    f.stop.store(true, Ordering::SeqCst);
                }
                if down(VK_F10) {
                    f.finish.store(true, Ordering::SeqCst);
                }
                let k = down(VK_F9);
                if k && !last {
                    f.pause.fetch_xor(true, Ordering::SeqCst);
                }
                last = k;
                thread::sleep(Duration::from_millis(12));
            }
        });
    }
}

struct Banner(HWND);
impl Banner {
    fn new() -> Result<Self> {
        unsafe {
            Ok(Self(CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("AutoFlow"),
                WS_POPUP | WS_VISIBLE | WS_BORDER,
                10,
                10,
                480,
                30,
                None,
                None,
                None,
                None,
            )?))
        }
    }
    fn pump(&self) {
        unsafe {
            let mut event = MSG::default();
            while PeekMessageW(&mut event, Some(self.0), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&event);
            }
        }
    }
    fn show(&self, msg: &str) {
        unsafe {
            let _ = SetWindowTextW(self.0, &HSTRING::from(msg));
            self.pump()
        }
    }
}
impl Drop for Banner {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub(super) fn resolve(
    ui: &IUIAutomation,
    root: &IUIAutomationElement,
    scope: &Target,
    pid: u32,
    wanted: &Target,
) -> Result<Option<IUIAutomationElement>> {
    unsafe {
        let list = root.FindAll(TreeScope_Descendants, &ui.CreateTrueCondition()?)?;
        let count = list.Length()?;
        if !(0..=2000).contains(&count) {
            return Err("Too many controls".into());
        }
        let mut hit = None;
        for i in 0..count {
            let el = list.GetElement(i)?;
            if el.CurrentControlType()?.0 != wanted.role {
                continue;
            }
            if let Some(c) = describe(&el, scope, pid)? {
                if c.target == *wanted {
                    if hit.is_some() {
                        return Err("Ambiguous control. Choose a unique target.".into());
                    }
                    hit = Some((el, c))
                }
            }
        }
        if let Some((el, c)) = hit {
            if locate(wanted, &[c]).is_ok() {
                return Ok(Some(el));
            }
        }
        Ok(None)
    }
}

// Only use semantic control operations. Text never traverses the clipboard.
pub(super) fn dispatch(
    el: &IUIAutomationElement,
    s: &Step,
    guard: impl Fn() -> Result<()>,
) -> Result<()> {
    unsafe {
        if el.CurrentIsPassword()?.as_bool()
            || !el.CurrentIsEnabled()?.as_bool()
            || el.CurrentIsOffscreen()?.as_bool()
        {
            return Err("Control no longer available".into());
        }
        match s.action {
            Action::Fill => {
                let p: IUIAutomationValuePattern = el.GetCurrentPatternAs(UIA_ValuePatternId)?;
                if p.CurrentIsReadOnly()?.as_bool() {
                    return Err("Field is read only".into());
                }
                guard()?;
                p.SetValue(&BSTR::from(s.value.as_str()))?;
                if p.CurrentValue()?.to_string() != s.value {
                    return Err("Field verification failed".into());
                }
            }
            Action::Invoke => {
                let p: IUIAutomationInvokePattern = el.GetCurrentPatternAs(UIA_InvokePatternId)?;
                guard()?;
                p.Invoke()?;
            }
            Action::SaveAs => {
                if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_S]
                    .into_iter()
                    .any(down)
                {
                    return Err("Release modifier keys".into());
                }
                let keys = [VK_CONTROL, VK_SHIFT, VK_S, VK_S, VK_SHIFT, VK_CONTROL];
                let input: Vec<_> = keys
                    .iter()
                    .enumerate()
                    .map(|(i, k)| INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: *k,
                                dwFlags: if i >= 3 {
                                    KEYEVENTF_KEYUP
                                } else {
                                    Default::default()
                                },
                                ..Default::default()
                            },
                        },
                    })
                    .collect();
                guard()?;
                if SendInput(&input, std::mem::size_of::<INPUT>() as i32) != 6 {
                    return Err("Shortcut was not fully delivered".into());
                }
            }
            Action::Wait => guard()?,
            _ => return Err("Expected a UI action".into()),
        }
    }
    Ok(())
}
struct Session {
    ui: IUIAutomation,
    pid: u32,
    base: HWND,
    exe: String,
}
impl Session {
    fn bind() -> Result<Self> {
        unsafe {
            let hwnd = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == std::process::id() {
                return Err("Select a different application during the countdown".into());
            }
            Ok(Self {
                ui: CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?,
                pid,
                base: GetAncestor(hwnd, GA_ROOTOWNER),
                exe: identity(pid)?,
            })
        }
    }
    fn active(&self) -> Result<HWND> {
        unsafe {
            let h = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != self.pid || GetAncestor(h, GA_ROOTOWNER) != self.base {
                return Err("Focus changed. Check the window before continuing.".into());
            }
            Ok(h)
        }
    }
    fn scope(&self, h: HWND) -> Result<(IUIAutomationElement, Target)> {
        unsafe {
            let root = self.ui.ElementFromHandle(h)?;
            let target = Target {
                version: 1,
                executable: self.exe.clone(),
                window_class: root.CurrentClassName()?.to_string(),
                automation_id: String::new(),
                role: 0,
                label: String::new(),
            };
            Ok((root, target))
        }
    }
    fn pick(&self, shortcut: bool) -> Result<Step> {
        let h = self.active()?;
        let (_, scope) = self.scope(h)?;
        unsafe {
            let el = if shortcut {
                self.ui.GetFocusedElement()?
            } else {
                let mut p = POINT::default();
                GetCursorPos(&mut p)?;
                if GetAncestor(WindowFromPoint(p), GA_ROOT) != h {
                    return Err("Point inside the selected window".into());
                }
                self.ui.ElementFromPoint(p)?
            };
            let c = describe(&el, &scope, self.pid)?
                .ok_or("Protected or unsupported target. Review recorded steps.")?;
            Self::step(c, shortcut)
        }
    }
    fn step(c: Candidate, shortcut: bool) -> Result<Step> {
        let action = if shortcut {
            Action::SaveAs
        } else {
            match c.target.role {
                50004 | 50030 => Action::Fill,
                50000 | 50011 => Action::Invoke,
                _ => return Err("Unsupported control type".into()),
            }
        };
        Ok(Step {
            target: c.target,
            prompt: action == Action::Fill,
            action,
            value: String::new(),
            timeout: 10,
        })
    }
}
#[cfg(test)]
pub(super) fn record_control(el: &IUIAutomationElement, scope: &Target, pid: u32) -> Result<Step> {
    Session::step(
        describe(el, scope, pid)?.ok_or("Unsupported control")?,
        false,
    )
}
pub fn work(
    kind: &str,
    f: &mut Flow,
    flags: &Flags,
    mut report: impl FnMut(usize, &str),
) -> Result<()> {
    let recording = kind == "record" || kind == "pick";
    if !recording {
        f.validate(kind != "highlight")?;
        if f.steps[0].web() {
            return super::browser::run(f, flags, report);
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let _apt = Apartment;
    let banner = Banner::new()?;
    for i in (1..=4).rev() {
        let m = format!("AutoFlow  •  Switch to the target window in {i}s    |    Esc cancels");
        banner.show(&m);
        report(0, &m);
        for _ in 0..40 {
            flags.check()?;
            thread::sleep(Duration::from_millis(25))
        }
    }
    let sess = Session::bind()?;
    if recording {
        let mut last = [false; 3];
        let mut shown = String::new();
        loop {
            flags.check()?;
            if flags.finish.load(Ordering::SeqCst) {
                break;
            }
            let paused = flags.pause.load(Ordering::SeqCst);
            let n = f.steps.len();
            let text = if paused {
                "Paused    |    F9 resume    F10 finish".into()
            } else {
                format!("REC    {n} steps    |    F8 pick    F9 pause    F10 finish    Esc stop")
            };
            if text != shown {
                banner.show(&text);
                report(n, &text);
                shown = text
            }
            banner.pump();
            let keys = [
                down(VK_LBUTTON),
                down(VK_F8),
                down(VK_CONTROL) && down(VK_SHIFT) && down(VK_S),
            ];
            let edge = |i: usize| keys[i] && !last[i];
            if !paused && (edge(0) || edge(1) || edge(2)) {
                if n >= 200 {
                    return Err("Step limit reached".into());
                }
                let step = sess.pick(edge(2))?;
                f.steps.push(step);
                if kind == "pick" {
                    break;
                }
            }
            last = keys;
            thread::sleep(Duration::from_millis(10));
        }
        if f.steps.is_empty() {
            return Err("No supported actions recorded".into());
        }
        return Ok(());
    }
    if f.steps[0].target.executable != sess.exe {
        return Err("Wrong application".into());
    }
    let plan = crate::program::compile(f)?;
    for inst in &plan {
        let s = &inst.step;
        if s.action == Action::VerifyFile && std::path::Path::new(&s.value).try_exists()? {
            return Err("Expected output already exists. Choose a fresh path.".into());
        }
    }
    let mut pc = 0;
    while pc < plan.len() {
        let inst = &plan[pc];
        let i = inst.source;
        let s = &inst.step;
        if s.action == Action::Else {
            pc = inst.jump;
            continue;
        }
        pc += 1;
        let msg = format!(
            "Step {} / {}    {:?}    |    F9 pause    Esc stop",
            pc,
            plan.len(),
            s.action
        );
        report(i, &msg);
        banner.show(&msg);
        let mut until = Instant::now() + Duration::from_secs(s.timeout as u64);
        loop {
            flags.check()?;
            if flags.pause.load(Ordering::SeqCst) {
                banner.show("Paused    |    F9 resume    Esc stop");
                while flags.pause.load(Ordering::SeqCst) {
                    banner.pump();
                    flags.check()?;
                    thread::sleep(Duration::from_millis(25))
                }
                until = Instant::now() + Duration::from_secs(s.timeout as u64);
                banner.show(&msg);
            }
            banner.pump();
            if Instant::now() >= until {
                return Err("Timed out. Check the target and last result.".into());
            }
            let h = sess.active()?;
            if s.action == Action::VerifyFile {
                if std::path::Path::new(&s.value).is_file() {
                    break;
                }
            } else {
                let (root, scope) = sess.scope(h)?;
                if matches!(s.action, Action::IfPresent | Action::IfText) {
                    let candidate = if scope.window_class == s.target.window_class {
                        resolve(&sess.ui, &root, &scope, sess.pid, &s.target)?
                    } else {
                        None
                    };
                    let yes = match candidate {
                        None => false,
                        Some(el) if s.action == Action::IfText => unsafe {
                            if el.CurrentIsPassword()?.as_bool() {
                                return Err("Protected control".into());
                            }
                            if matches!(s.target.role, 50004 | 50030) {
                                let field: IUIAutomationValuePattern =
                                    el.GetCurrentPatternAs(UIA_ValuePatternId)?;
                                field.CurrentValue()?.to_string().contains(&s.value)
                            } else {
                                el.CurrentName()?.to_string().contains(&s.value)
                            }
                        },
                        Some(_) => true,
                    };
                    if !yes {
                        pc = inst.jump
                    }
                    break;
                }
                if scope.window_class == s.target.window_class {
                    if let Some(el) = resolve(&sess.ui, &root, &scope, sess.pid, &s.target)? {
                        let guard = || -> Result<()> {
                            flags.check()?;
                            if flags.pause.load(Ordering::SeqCst)
                                || Instant::now() >= until
                                || sess.active()? != h
                            {
                                return Err("Dispatch interrupted".into());
                            }
                            let c = describe(&el, &scope, sess.pid)?.ok_or("Control changed")?;
                            locate(&s.target, &[c])?;
                            if sess.active()? != h
                                || flags.pause.load(Ordering::SeqCst)
                                || Instant::now() >= until
                            {
                                return Err("Window or session state changed".into());
                            }
                            flags.check()
                        };
                        if kind == "highlight" {
                            guard()?;
                            unsafe {
                                use windows::Win32::Graphics::Gdi::*;
                                let rect = el.CurrentBoundingRectangle()?;
                                let dc = GetDC(None);
                                let _ = DrawFocusRect(dc, &rect);
                                thread::sleep(Duration::from_millis(900));
                                let _ = DrawFocusRect(dc, &rect);
                                ReleaseDC(None, dc);
                            }
                        } else {
                            dispatch(&el, s, guard)?;
                        }
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(100));
        }
        report(i + 1, "Step completed");
        thread::sleep(Duration::from_millis(175));
    }
    report(f.steps.len(), "Workflow completed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_lookup_cannot_dispatch() {
        let flags = Flags::default();
        let worker = flags.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let job = thread::spawn(move || {
            rx.recv().unwrap();
            worker.check().is_ok()
        });
        flags.stop.store(true, Ordering::SeqCst);
        tx.send(()).unwrap();
        assert!(!job.join().unwrap());
    }
    #[test]
    fn edit_placeholder_never_contains_input() -> Result<()> {
        let item = Candidate {
            target: Target {
                version: 1,
                executable: "demo.exe".into(),
                role: 50004,
                window_class: "Test".into(),
                automation_id: "Filename".into(),
                label: String::new(),
            },
            rect: [1, 2, 3, 4],
            visible: true,
            enabled: true,
        };
        let step = Session::step(item, false)?;
        assert_eq!(step.action, Action::Fill);
        assert!(step.prompt && step.value.is_empty());
        Ok(())
    }
}
