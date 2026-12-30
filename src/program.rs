//! Validate and expand bounded loops before any side effect.
//! Branch targets are instruction offsets, never user-provided jumps.
use crate::{
    flow::{Action::*, Flow, Step},
    Result,
};
#[derive(Debug)]
pub struct Instruction {
    pub source: usize,
    pub step: Step,
    pub jump: usize,
}
pub fn compile(f: &Flow) -> Result<Vec<Instruction>> {
    let mut out: Vec<Instruction> = Vec::new();
    let mut loops = vec![];
    let mut branches = Vec::new();
    let mut stack = Vec::new();
    for (source, s) in f.steps.iter().enumerate() {
        if matches!(s.action, Repeat | IfPresent | IfText) {
            if stack.len() >= 8 {
                return Err("Use at most eight nested blocks".into());
            }
            stack.push(s.action.clone());
        }
        match s.action {
            Repeat => {
                let count = s.value.parse::<usize>()?;
                if !(1..=100).contains(&count) {
                    return Err("Repeat count must be 1–100".into());
                }
                loops.push((out.len(), count));
                continue;
            }
            IfPresent | IfText => branches.push(out.len()),
            Else => {
                if !matches!(stack.last(), Some(IfPresent | IfText)) {
                    return Err("Else needs an open If".into());
                }
                *stack.last_mut().unwrap() = Else;
                let prev = branches.pop().unwrap();
                let n = out.len();
                if prev + 1 == n {
                    return Err("Empty If block".into());
                }
                out[prev].jump = n + 1;
                branches.push(n)
            }
            End => {
                if stack.pop().ok_or("Unexpected End")? == Repeat {
                    let (start, times) = loops.pop().unwrap();
                    let size = out.len() - start;
                    if size == 0 || start + size * times > 1000 {
                        return Err(
                            "Repeat must contain steps and expand to at most 1000 instructions"
                                .into(),
                        );
                    }
                    let body: Vec<Instruction> = out.drain(start..).collect();
                    for i in 0..times {
                        for inst in &body {
                            let mut step = inst.step.clone();
                            let n = (i + 1).to_string();
                            step.value = step.value.replace("{{index}}", &n);
                            if step.web() {
                                step.target.automation_id =
                                    step.target.automation_id.replace("{{index}}", &n)
                            }
                            out.push(Instruction {
                                source: inst.source,
                                step,
                                jump: if inst.jump > 0 {
                                    inst.jump + i * size
                                } else {
                                    0
                                },
                            })
                        }
                    }
                } else {
                    let prev = branches.pop().unwrap();
                    let n = out.len();
                    if prev + 1 == n {
                        return Err("Empty conditional block".into());
                    }
                    out[prev].jump = n;
                }
                continue;
            }
            _ => {}
        }
        if out.len() >= 1000 {
            return Err("Too many expanded steps".into());
        }
        out.push(Instruction {
            source,
            step: s.clone(),
            jump: 0,
        })
    }
    if !stack.is_empty() {
        return Err("Add End to close each If and Repeat".into());
    }
    if out.is_empty() {
        return Err("No steps".into());
    }
    if out[0].step.web() && out[0].step.action != Navigate {
        return Err("Start a browser workflow with Open URL".into());
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(actions: Vec<crate::flow::Action>) -> Flow {
        let mut f = crate::flow::tests::demo();
        let s = f.steps.remove(0);
        for action in actions {
            let value = if action == Repeat {
                "2"
            } else {
                "item-{{index}}"
            }
            .into();
            f.steps.push(Step {
                action,
                value,
                ..s.clone()
            })
        }
        f
    }
    #[test]
    fn repeat_conditional() {
        let p = compile(&fixture(vec![
            Repeat, IfPresent, Fill, Else, Wait, End, End,
        ]))
        .unwrap();
        assert_eq!(p.len(), 8);
        assert_eq!((p[0].jump, p[2].jump, p[4].jump, p[6].jump), (3, 4, 7, 8));
        assert_eq!(p[5].step.value, "item-2");
    }
    #[test]
    fn saved_browser_program() -> Result<()> {
        let mut f = fixture(vec![
            Navigate, Repeat, IfPresent, Click, Else, Wait, End, End,
        ]);
        for step in &mut f.steps {
            step.prompt = false;
            step.target.executable = "browser:edge".into();
            step.target.automation_id = "#row-{{index}}".into();
        }
        f.steps[0].value = "https://example.org".into();
        let c = rusqlite::Connection::open_in_memory()?;
        crate::flow::init(&c)?;
        crate::flow::library(&c, "save", 0, Some(f))?;
        let body = crate::flow::library(&c, "list", 0, None)?;
        let saved: Flow = serde_json::from_value(body["flows"][0]["flow"].clone())?;
        saved.validate(true)?;
        let plan = compile(&saved)?;
        assert_eq!(plan[2].step.target.automation_id, "#row-1");
        assert_eq!(plan[6].step.target.automation_id, "#row-2");
        assert_eq!(plan[5].jump, 8);
        Ok(())
    }
    #[test]
    fn invalid_programs() {
        for a in [
            vec![End],
            vec![IfPresent, Else, Fill, End],
            vec![Else, Wait],
            vec![Repeat, Wait],
            vec![Repeat, End],
            vec![IfPresent, Wait, Else, Wait, Else, Wait, End],
        ] {
            assert!(compile(&fixture(a)).is_err())
        }
        let mut f = fixture(vec![Repeat, Repeat, Wait, End, End]);
        for i in 0..2 {
            f.steps[i].value = "100".into()
        }
        assert!(compile(&f).is_err())
    }
}
