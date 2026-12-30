use super::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum Action {
    Invoke,
    Fill,
    Wait,
    SaveAs,
    VerifyFile,
    Repeat,
    IfPresent,
    IfText,
    Else,
    End,
    Navigate,
    Click,
    Type,
    Select,
    Press,
    ExpectText,
    Download,
    SwitchTab,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub target: Target,
    pub action: Action,
    pub timeout: u32,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub prompt: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub version: u8,
    pub name: String,
    pub steps: Vec<Step>,
}
impl Step {
    pub fn web(&self) -> bool {
        self.target.executable == "browser:edge"
    }
    fn keeps_value(&self) -> bool {
        !self.prompt
            || matches!(
                self.action,
                Action::Repeat | Action::Navigate | Action::Press | Action::SwitchTab
            )
    }
}
impl Flow {
    pub fn validate(&self, execute: bool) -> Result<()> {
        if self.version != 1
            || self.name.trim().is_empty()
            || self.name.len() > 180
            || self.steps.is_empty()
            || self.steps.len() > 200
        {
            return Err("Provide a name and 1–200 steps".into());
        }
        for s in &self.steps {
            s.target.validate()?;
            if s.target.executable != self.steps[0].target.executable {
                return Err("All steps must belong to one application".into());
            }
            if !(1..=60).contains(&s.timeout) {
                return Err("Timeout must be 1–60 seconds".into());
            }
            if s.value.contains('\0') || s.value.len() > 65536 {
                return Err("Invalid input".into());
            }
            use Action::*;
            if !matches!(s.action, Wait | Repeat | IfPresent | IfText | Else | End)
                && matches!(
                    s.action,
                    Navigate | Click | Type | Select | Press | ExpectText | Download | SwitchTab
                ) != s.web()
            {
                return Err("Wrong action for application".into());
            }
            if s.web()
                && !matches!(s.action, Navigate | Repeat | Else | End | SwitchTab)
                && s.target.automation_id.trim().is_empty()
            {
                return Err("Add a CSS selector".into());
            }
            if matches!(
                s.action,
                Fill | VerifyFile
                    | Repeat
                    | Navigate
                    | Type
                    | Select
                    | Press
                    | ExpectText
                    | IfText
                    | SwitchTab
            ) && (execute || s.keeps_value())
                && s.value.is_empty()
            {
                return Err("Provide all required values".into());
            }
            if s.action == Action::Fill && !matches!(s.target.role, 50004 | 50030) {
                return Err("Fill requires an edit control".into());
            }
            if s.action == Action::Invoke && !matches!(s.target.role, 50000 | 50011) {
                return Err("Only buttons and menu items support Invoke".into());
            }
            if s.action == Action::VerifyFile && !s.value.is_empty() {
                let b = s.value.as_bytes();
                if b.len() < 4
                    || !b[0].is_ascii_alphabetic()
                    || &b[1..3] != b":\\"
                    || s.value[3..].contains(':')
                {
                    return Err("Use a local absolute file path".into());
                }
            }
        }
        crate::program::compile(self)?;
        Ok(())
    }
}
pub fn init(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS flows(id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY, stamp TEXT DEFAULT(datetime('now','localtime')), outcome TEXT NOT NULL);")?;
    crate::schedule::init(c)?;
    Ok(())
}
pub fn library(c: &Connection, op: &str, id: i64, flow: Option<Flow>) -> Result<Value> {
    match op {
        "save" => {
            let mut f = flow.ok_or("Missing workflow")?;
            for s in &mut f.steps {
                if !s.keeps_value() {
                    s.value.clear()
                }
            }
            f.validate(false)?;
            let body = serde_json::to_string(&f)?;
            if id == 0 {
                c.execute("INSERT INTO flows(body) VALUES(?)", [body])?;
                return Ok(json!(c.last_insert_rowid()));
            }
            if c.execute("UPDATE flows SET body=? WHERE id=?", params![body, id])? != 1 {
                return Err("Workflow no longer exists".into());
            }
            Ok(json!(id))
        }
        "delete" => {
            c.execute("DELETE FROM flows WHERE id=?", [id])?;
            Ok(Value::Null)
        }
        "clear" => {
            c.execute("DELETE FROM runs", [])?;
            Ok(Value::Null)
        }
        "list" => {
            let mut q = c.prepare("SELECT id,body FROM flows ORDER BY id DESC")?;
            let mut rows = q.query([])?;
            let mut all = vec![];
            while let Some(r) = rows.next()? {
                let doc: Flow = serde_json::from_str(&r.get::<_, String>(1)?)?;
                all.push(json!({"id":r.get::<_,i64>(0)?,"flow":doc}));
            }
            let mut q = c.prepare("SELECT stamp,outcome FROM runs ORDER BY id DESC LIMIT 50")?;
            let runs = q
                .query_map([], |r| {
                    Ok(json!([r.get::<_, String>(0)?, r.get::<_, String>(1)?]))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!({"flows":all,"runs":runs}))
        }
        _ => Err("Unknown operation".into()),
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn demo() -> Flow {
        Flow {
            version: 1,
            name: "Demo".into(),
            steps: vec![Step {
                action: Action::Fill,
                target: Target {
                    version: 1,
                    role: 50004,
                    automation_id: "edit".into(),
                    executable: "app.exe".into(),
                    window_class: "W".into(),
                    label: String::new(),
                },
                value: "dummy-private".into(),
                prompt: true,
                timeout: 10,
            }],
        }
    }
    #[test]
    fn input_is_ephemeral() -> Result<()> {
        let c = Connection::open_in_memory()?;
        init(&c)?;
        let id = library(&c, "save", 0, Some(demo()))?.as_i64().unwrap();
        let entries = library(&c, "list", 0, None)?;
        assert!(!entries.to_string().contains("dummy-private"));
        let f: Flow = serde_json::from_value(entries["flows"][0]["flow"].clone())?;
        assert!(f.validate(true).is_err());
        library(&c, "delete", id, None)?;
        assert_eq!(library(&c, "list", 0, None)?["flows"], json!([]));
        Ok(())
    }
    #[test]
    fn bad_steps() {
        let mut f = demo();
        assert!(f.validate(true).is_ok());
        f.steps[0].timeout = 0;
        assert!(f.validate(true).is_err());
        f.steps[0].timeout = 5;
        f.steps[0].action = Action::Invoke;
        assert!(f.validate(true).is_err());
        f.steps[0].action = Action::VerifyFile;
        f.steps[0].value = r"\\server\report".into();
        assert!(f.validate(true).is_err());
        f.steps[0].value = r"C:\test.txt".into();
        assert!(f.validate(true).is_ok());
        f.steps.push(demo().steps.remove(0));
        f.steps[1].target.executable = "elsewhere".into();
        assert!(f.validate(true).is_err())
    }
}

#[test]
fn storage_survives_relocation() -> Result<()> {
    let path = std::env::temp_dir().join(format!(
        "autoflow-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let dest = path.with_extension("moved.sqlite");
    {
        let c = Connection::open(&path)?;
        init(&c)?;
        let mut f = tests::demo();
        f.steps[0].prompt = false;
        let id = library(&c, "save", 0, Some(f.clone()))?.as_i64().unwrap();
        f.name = "Renamed".into();
        library(&c, "save", id, Some(f.clone()))?;
        library(&c, "save", 0, Some(f))?;
        c.execute("INSERT INTO runs(outcome) VALUES('Completed')", [])?;
    }
    fs::rename(path, &dest)?;
    {
        let c = Connection::open(&dest)?;
        init(&c)?;
        let v = library(&c, "list", 0, None)?;
        assert_eq!(v["flows"].as_array().unwrap().len(), 2);
        assert_eq!(v["flows"][1]["flow"]["name"], "Renamed");
        assert_eq!(v["runs"][0][1], "Completed");
        library(&c, "clear", 0, None)?;
        assert_eq!(library(&c, "list", 0, None)?["runs"], json!([]));
    }
    fs::remove_file(dest)?;
    Ok(())
}
