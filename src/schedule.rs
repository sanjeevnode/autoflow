//! A local wall-clock schedule. Atomically consume each occurrence once.
//! Expired runs are skipped, never replayed in a catch-up burst.
use super::*;
use flow::Flow;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

pub fn init(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS schedules(flow_id INTEGER PRIMARY KEY, due INTEGER NOT NULL, days INTEGER NOT NULL CHECK(days IN (0,1,7)));
 CREATE TRIGGER IF NOT EXISTS disable_on_edit AFTER UPDATE OF body ON flows BEGIN DELETE FROM schedules WHERE flow_id=NEW.id; END;
 CREATE TRIGGER IF NOT EXISTS disable_on_delete AFTER DELETE ON flows BEGIN DELETE FROM schedules WHERE flow_id=OLD.id; END;")?;
    Ok(())
}

pub fn command(
    c: &mut Connection,
    op: &str,
    id: i64,
    due: i64,
    days: i32,
    now: i64,
) -> Result<Value> {
    match op {
        "list" => {
            let mut q = c.prepare("SELECT flow_id,due,days FROM schedules ORDER BY due")?;
            let list=q.query_map([],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"due":r.get::<_,i64>(1)?,"days":r.get::<_,i32>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!(list))
        }
        "remove" => {
            c.execute("DELETE FROM schedules WHERE flow_id=?", [id])?;
            Ok(Value::Null)
        }
        "set" => {
            if due <= now || due > now + 315576000 || ![0, 1, 7].contains(&days) {
                return Err("Choose a future date within ten years".into());
            }
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let body: String =
                tx.query_row("SELECT body FROM flows WHERE id=?", [id], |r| r.get(0))?;
            let f: Flow = serde_json::from_str(&body)?;
            f.validate(true).map_err(|_| {
                "Scheduled workflows require valid steps and saved values for every input"
            })?;
            tx.execute(
                "INSERT OR REPLACE INTO schedules VALUES(?,?,?)",
                params![id, due, days],
            )?;
            tx.commit()?;
            Ok(Value::Null)
        }
        "tick" => {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let row=tx.query_row("SELECT flow_id,due,days,body FROM schedules JOIN flows ON id=flow_id WHERE due<=? ORDER BY due LIMIT 1",[now],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i32>(2)?,r.get::<_,String>(3)?))).optional()?;
            let Some((id, at, interval, body)) = row else {
                return Ok(Value::Null);
            };
            if interval == 0 {
                tx.execute("DELETE FROM schedules WHERE flow_id=?", [id])?;
            } else {
                let mut next = at;
                for _ in 0..4000 {
                    next = tx.query_row(
                        "SELECT unixepoch(?, 'unixepoch','localtime',? || ' days','utc')",
                        params![next, interval],
                        |r| r.get(0),
                    )?;
                    if next > now {
                        break;
                    }
                }
                if next <= now {
                    return Err("Invalid recurring date".into());
                }
                tx.execute(
                    "UPDATE schedules SET due=? WHERE flow_id=?",
                    params![next, id],
                )?;
            }
            let f: Flow = serde_json::from_str(&body)?;
            let value = if now - at > 60 {
                tx.execute(
                    "INSERT INTO runs(outcome) VALUES(?)",
                    [format!("{} · Missed schedule", f.name)],
                )?;
                json!({"missed":true})
            } else {
                json!({"flow":f})
            };
            tx.commit()?;
            Ok(value)
        }
        _ => Err("Unknown scheduling command".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_lifecycle() -> Result<()> {
        let mut c = Connection::open_in_memory()?;
        flow::init(&c)?;
        let mut f = flow::tests::demo();
        let id = flow::library(&c, "save", 0, Some(f.clone()))?
            .as_i64()
            .unwrap();
        let n = 1800000000;
        assert!(command(&mut c, "set", id, n + 5, 0, n).is_err());
        f.steps[0].prompt = false;
        flow::library(&c, "save", id, Some(f.clone()))?;
        for period in [0, 1, 7] {
            command(&mut c, "set", id, n + 30, period, n)?;
            assert!(command(&mut c, "tick", 0, 0, 0, n)?.is_null());
            assert_eq!(
                command(&mut c, "tick", 0, 0, 0, n + 30)?["flow"]["name"],
                "Demo"
            );
            assert!(command(&mut c, "tick", 0, 0, 0, n + 31)?.is_null());
            let list = command(&mut c, "list", 0, 0, 0, n)?;
            if period == 0 {
                assert_eq!(list, json!([]))
            } else {
                assert!(list[0]["due"].as_i64().unwrap() > n + 80000)
            }
        }
        assert_eq!(
            command(&mut c, "tick", 0, 0, 0, n + 1000000)?["missed"],
            true
        );
        flow::library(&c, "save", id, Some(f))?;
        assert_eq!(command(&mut c, "list", 0, 0, 0, n)?, json!([]));
        Ok(())
    }
}
