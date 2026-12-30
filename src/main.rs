#![cfg_attr(all(windows, feature = "gui"), windows_subsystem = "windows")]
#[cfg(all(windows, feature = "gui"))]
mod app;
#[cfg(windows)]
mod desktop;
#[cfg(any(windows, test))]
mod flow;
#[cfg(any(windows, test))]
mod program;
#[cfg(any(windows, test))]
mod schedule;
use serde::{Deserialize, Serialize};
use std::{env, fs, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    version: u8,
    executable: String,
    window_class: String,
    role: i32,
    automation_id: String,
    label: String,
}
impl Target {
    fn validate(&self) -> Result<()> {
        if self.version != 1
            || self.executable.trim().is_empty()
            || self.window_class.trim().is_empty()
            || self.role <= 0
        {
            return Err("Invalid scope or unsupported selector version".into());
        }
        if self.automation_id.trim().is_empty() && self.label.trim().is_empty() {
            return Err("No reliable name or automation ID. Select another control.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    target: Target,
    rect: [i32; 4],
    enabled: bool,
    visible: bool,
}

fn locate<'a>(target: &Target, items: &'a [Candidate]) -> Result<&'a Candidate> {
    target.validate()?;
    let mut matches = items.iter().filter(|c| c.target == *target);
    let found = matches.next().ok_or("No matching control")?;
    if matches.next().is_some() {
        return Err("Ambiguous control".into());
    }
    let [l, t, r, b] = found.rect;
    if !found.visible || !found.enabled || l >= r || t >= b {
        return Err("Control unavailable".into());
    }
    Ok(found)
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    match (arg(0),args.len()){
        ("match",3)=>{
            let target=serde_json::from_slice(&fs::read(arg(1))?)?;
            let items:Vec<Candidate>=serde_json::from_slice(&fs::read(arg(2))?)?;
            println!("{}",serde_json::to_string(locate(&target,&items)?)?);
        }
        #[cfg(windows)]
        ("inspect",1|2)|("find",2)|("scan",1)=>desktop::run(arg(0),arg(1))?,
        #[cfg(not(windows))]
        ("inspect"|"find"|"scan",_)=>return Err("Live inspection requires Windows".into()),
        ("--help",1)|("",0)=>println!("AutoFlow | read-only inspector\n  inspect [new-target.json]  Capture control under pointer\n  find target.json           Resolve in foreground window\n  scan                       List supported foreground controls\n  match target.json list.json  Test using a saved list\nSwitch to the target window within 4 seconds for live commands."),
        _=>return Err("Invalid arguments. Use --help".into())
    }
    Ok(())
}
fn main() -> ExitCode {
    #[cfg(all(windows, feature = "gui"))]
    if env::args_os().len() == 1 {
        return app::start();
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("AutoFlow stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Candidate {
        Candidate {
            target: Target {
                version: 1,
                executable: "app.exe".into(),
                window_class: "dialog".into(),
                role: 50000,
                automation_id: "save".into(),
                label: "Save".into(),
            },
            rect: [10, 10, 50, 40],
            visible: true,
            enabled: true,
        }
    }
    #[test]
    fn moved_and_resized() {
        let target = sample().target;
        for i in 0..30 {
            let mut c = sample();
            c.rect = [i, i, 100 + 2 * i, 80 + i];
            assert_eq!(locate(&target, &[c]).unwrap().rect[0], i);
        }
    }
    #[test]
    fn ambiguous_even_if_disabled() {
        let mut other = sample();
        other.enabled = false;
        assert!(locate(&sample().target, &[sample(), other]).is_err());
    }
    #[test]
    fn wrong_scope_or_label() {
        for field in ["executable", "window_class", "automation_id", "label"] {
            let mut value = serde_json::to_value(sample()).unwrap();
            value["target"][field] = "other".into();
            assert!(locate(&sample().target, &[serde_json::from_value(value).unwrap()]).is_err());
        }
    }
    #[test]
    fn hidden_disabled_and_empty() {
        for c in [
            Candidate {
                visible: false,
                ..sample()
            },
            Candidate {
                enabled: false,
                ..sample()
            },
            Candidate {
                rect: [0; 4],
                ..sample()
            },
        ] {
            assert!(locate(&sample().target, &[c]).is_err());
        }
    }
    #[test]
    fn reject_unknown_versions_and_unidentified_controls() {
        let mut t = sample().target;
        t.version = 2;
        assert!(t.validate().is_err());
        t.version = 1;
        t.label.clear();
        t.automation_id.clear();
        assert!(t.validate().is_err());
    }
    #[test]
    fn roundtrip() {
        let t = sample().target;
        assert_eq!(
            t,
            serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap()
        );
    }
}
