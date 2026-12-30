//! Read-only UI Automation. Never request edit values or window titles.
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
        let list = root.FindAll(TreeScope_Descendants, &ui.CreateTrueCondition()?)?;
        let count = list.Length()?;
        if !(0..=2000).contains(&count) {
            return Err("Window too complex for this preview".into());
        }
        let mut items = Vec::new();
        for i in 0..count {
            if let Some(c) = describe(&list.GetElement(i)?, &scope, pid)? {
                items.push(c)
            }
        }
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
