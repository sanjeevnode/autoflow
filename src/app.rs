use crate::{
    desktop::engine::{self, Flags},
    flow::{self, Flow},
    *,
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{atomic::Ordering, Arc, Mutex},
};

struct App {
    db: PathBuf,
    job: Mutex<Option<(Flags, Arc<Mutex<Value>>)>>,
}

#[tauri::command]
fn library(
    window: tauri::WebviewWindow,
    state: tauri::State<App>,
    op: String,
    id: i64,
    flow: Option<Flow>,
) -> std::result::Result<Value, String> {
    let c = Connection::open(&state.db).map_err(|e| e.to_string())?;
    let result = flow::library(&c, &op, id, flow).map_err(|e| e.to_string())?;
    if op == "list" {
        let _ = window.set_title("AutoFlow - Local workspace");
    }
    Ok(result)
}

#[tauri::command]
fn calendar(
    state: tauri::State<App>,
    op: String,
    id: i64,
    due: i64,
    days: i32,
) -> std::result::Result<Value, String> {
    let mut c = Connection::open(&state.db).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs() as i64;
    crate::schedule::command(&mut c, &op, id, due, days, now).map_err(|e| e.to_string())
}

#[tauri::command]
fn session(
    state: tauri::State<App>,
    op: String,
    flow: Option<Flow>,
) -> std::result::Result<Value, String> {
    let mut lock = state.job.lock().map_err(|_| "Session state unavailable")?;
    if let Some((flags, status)) = &*lock {
        match op.as_str() {
            "stop" => flags.stop.store(true, Ordering::SeqCst),
            "finish" => flags.finish.store(true, Ordering::SeqCst),
            "pause" => {
                flags.pause.fetch_xor(true, Ordering::SeqCst);
            }
            "poll" => {}
            _ => return Err("Session already active".into()),
        }
        let mut v = status.lock().unwrap().clone();
        v["paused"] = json!(flags.pause.load(Ordering::SeqCst));
        if v["done"] == true && op == "poll" {
            *lock = None;
        }
        return Ok(v);
    }
    if !matches!(op.as_str(), "record" | "run" | "highlight" | "pick") {
        return Err("No session".into());
    }
    let mut f = flow.ok_or("No workflow")?;
    let capture = op == "record" || op == "pick";
    if capture {
        f.steps.clear()
    }
    let flags = Flags::default();
    let status = Arc::new(Mutex::new(json!({"index":0,"message":"Starting…"})));
    *lock = Some((flags.clone(), status.clone()));
    let db = state.db.clone();
    std::thread::spawn(move || {
        flags.monitor();
        let mut index = 0;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            engine::work(&op, &mut f, &flags, |i, msg| {
                index = i;
                *status.lock().unwrap() = json!({"index":i,"message":msg});
            })
            .map_err(|e| e.to_string())
        }))
        .unwrap_or_else(|_| Err("Session interrupted".into()));
        flags.done.store(true, Ordering::SeqCst);
        let success = result.is_ok();
        let message = result.err().unwrap_or_else(|| {
            if capture {
                "Recording ready for review"
            } else if op == "highlight" {
                "Target found"
            } else {
                "Run completed"
            }
            .into()
        });
        let mut logged = true;
        if op == "run" {
            let summary = format!(
                "{} · {} · {index}/{} steps",
                f.name,
                if success { "Completed" } else { "Stopped" },
                f.steps.len()
            );
            logged = Connection::open(db)
                .and_then(|c| c.execute("INSERT INTO runs(outcome) VALUES(?)", [summary]))
                .is_ok();
        }
        *status.lock().unwrap() = json!({"done":true,"ok":success,"message":message,"index":index,"steps":if capture{Some(f.steps)}else{None},"logged":logged});
    });
    Ok(json!({"index":0,"message":"Starting…"}))
}

fn launch() -> Result<()> {
    let base = env::current_exe()?.parent().unwrap().to_path_buf();
    let data = base.join("data");
    fs::create_dir_all(&data)?;
    let db = data.join("workflows.sqlite");
    flow::init(&Connection::open(&db)?)?;
    // Set process environment before creating any worker or webview.
    env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("profile"));
    env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS","--disable-background-timer-throttling --disable-background-networking --disable-component-update --disable-sync --disable-features=msEdgeShoppingAssistant");
    let runtime = base.join("runtime");
    if runtime.join("msedgewebview2.exe").exists() {
        env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", runtime)
    } else if base.join("portable.txt").exists() {
        return Err("Missing runtime. Extract the entire portable ZIP.".into());
    }
    tauri::Builder::default()
        .manage(App {
            db,
            job: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![library, session, calendar])
        .run(tauri::generate_context!())?;
    Ok(())
}

pub fn start() -> ExitCode {
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            use windows::{
                core::{w, HSTRING},
                Win32::UI::WindowsAndMessaging::*,
            };
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(format!(
                        "Could not start AutoFlow. Extract to a writable local folder.\n{e}"
                    )),
                    w!("AutoFlow"),
                    MB_ICONERROR,
                );
            }
            ExitCode::FAILURE
        }
    }
}
