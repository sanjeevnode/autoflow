import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./style.css";
type Step = {
  target: {
    version: number;
    executable: string;
    automation_id: string;
    label: string;
    role: number;
    window_class: string;
  };
  action: string;
  value: string;
  prompt: boolean;
  timeout: number;
};
type Flow = { name: string; steps: Step[]; version: number };
const blank = (): Flow => ({
  name: "Untitled workflow",
  version: 1,
  steps: [],
});
const invoke = (cmd: string, data: any) =>
  (window as any).__TAURI__.core.invoke(cmd, data);
const lib = (op: string, id = 0, flow: Flow | null = null) =>
  invoke("library", { op, id, flow });
const session = (op: string, flow: Flow | null = null) =>
  invoke("session", { op, flow });
const calendar = (op: string, id = 0, due = 0, days = 0) =>
  invoke("calendar", { op, id, due, days });
const titles = {
  Navigate: "Open URL",
  Click: "Click",
  Type: "Fill web field",
  Select: "Select option",
  ExpectText: "Verify text",
  Press: "Press key",
  Download: "Download file",
  SwitchTab: "Switch tab",
  Repeat: "Repeat",
  IfPresent: "If available",
  IfText: "If text contains",
  Else: "Else",
  End: "End block",
  Invoke: "Press button",
  Wait: "Wait for control",
  SaveAs: "Save as  ·  Ctrl Shift S",
  Fill: "Fill field",
  VerifyFile: "Check new file",
};
const blocks = ["Repeat", "Else", "End"];
const webActions = [
  "Navigate",
  "Click",
  "Type",
  "Select",
  "Wait",
  "Press",
  "ExpectText",
  "Download",
  "SwitchTab",
  "IfPresent",
  "IfText",
];
const hasSelector = (a: string) =>
  !["Navigate", "SwitchTab", ...blocks].includes(a);
const needsValue = (a: string) =>
  [
    "Navigate",
    "Type",
    "Select",
    "ExpectText",
    "Press",
    "SwitchTab",
    "IfText",
    "Repeat",
  ].includes(a);
const webStep = (action: string): Step => ({
  target: {
    executable: "browser:edge",
    version: 1,
    window_class: "Edge",
    role: 1,
    automation_id: hasSelector(action) ? "" : action,
    label: "",
  },
  action,
  value:
    action === "Press"
      ? "Enter"
      : action === "Repeat"
        ? "2"
        : action === "SwitchTab"
          ? "1"
          : "",
  prompt: action === "Type",
  timeout: 15,
});
const targetName = (s: Step) =>
  s.action === "Navigate"
    ? s.value
    : s.action === "Repeat"
      ? s.value + " times"
      : blocks.includes(s.action)
        ? ""
        : s.target.label || s.target.automation_id;
const valueLabel = {
  Type: "Text to enter",
  Navigate: "URL including http:// or https://",
  Select: "Option value",
  Press: "Key",
  ExpectText: "Expected visible text",
  SwitchTab: "Tab number (starts at 1)",
  Repeat: "Times (1–100)",
  IfText: "Text to match",
};
function webFlow() {
  return { ...blank(), name: "Browser workflow", steps: [webStep("Navigate")] };
}

const exe = (s: Step) => s?.target.executable==="browser:edge"?"Microsoft Edge":s?.target.executable.split("\\").pop();
function App() {
  const [data, setData] = useState({ flows: [], runs: [] }),
    [id, setId] = useState(0),
    [flow, setFlow] = useState(blank);
  const [selected, pick] = useState(0),
    [dirty, mark] = useState(false),
    [history, showHistory] = useState(false);
  const [msg, notice] = useState(""),
    [ask, confirm] = useState(null),
    [busy, status] = useState(null),
    [resume, setResume] = useState(null);
  const { steps } = flow,
    s = steps[selected];
  const web = steps[0]?.target.executable === "browser:edge";
  const structured = steps.some(
    (t) => blocks.includes(t.action) || t.action.startsWith("If"),
  );
  const [alarms, setAlarms] = useState([]);
  const alarm = alarms.find((x) => x.id === id);
  const scheduling = React.useRef(false);
  const report = (e) => notice(String(e));
  async function refresh() {
    setData(await lib("list"));
    setAlarms((await calendar("list")) || []);
  }
  useEffect(() => {
    refresh().catch(report);
  }, []);
  useEffect(() => {
    if (busy || ask || !alarms.length) return;
    const timer = setInterval(async () => {
      if (scheduling.current) return;
      scheduling.current = true;
      try {
        const due = await calendar("tick");
        if (due?.flow) await run("run", 0, due.flow.steps.length, due.flow);
        if (due) await refresh();
      } catch (e) {
        report(e);
      } finally {
        scheduling.current = false;
      }
    }, 4000);
    return () => clearInterval(timer);
  }, [busy, ask, alarms]);
  function schedule() {
    const start = new Date(alarm ? alarm.due * 1000 : Date.now() + 120000);
    const local = new Date(start.getTime() - start.getTimezoneOffset() * 60000)
      .toISOString()
      .slice(0, 16);
    let when = local,
      period = alarm?.days || 0;
    prompt(
      "Schedule workflow",
      <>
        <label>Start on this PC (local time)</label>
        <input
          aria-label="Schedule start"
          type="datetime-local"
          defaultValue={local}
          onChange={(e) => (when = e.target.value)}
        />
        <label>Repeat</label>
        <select
          aria-label="Frequency"
          defaultValue={period}
          onChange={(e) => (period = Number(e.target.value))}
        >
          <option value="0">Once</option>
          <option value="1">Daily</option>
          <option value="7">Weekly</option>
        </select>
        <p>
          Runs without another confirmation. Keep AutoFlow open and Windows
          unlocked.{" "}
          {web
            ? "A new Edge session will open."
            : "Keep the correct target window in front."}{" "}
          Runs missed by over a minute are skipped. Saving changes disables this
          schedule.
        </p>
        {alarm && (
          <button
            onClick={async () => {
              confirm(null);
              try {
                await calendar("remove", id);
                await refresh();
                notice("Schedule disabled");
              } catch (e) {
                report(e);
              }
            }}
          >
            Disable schedule
          </button>
        )}
      </>,
      async () => {
        const due = Date.parse(when) / 1000;
        if (!Number.isFinite(due)) throw Error("Choose a date and time");
        await calendar("set", id, due, period);
        await refresh();
        notice("Schedule enabled");
      },
      "Enable schedule",
    );
  }
  function append(action: string) {
    const step = web
      ? webStep(action)
      : {
          ...s,
          action,
          value: action === "Repeat" ? "2" : "",
          prompt: action === "VerifyFile",
        };
    change({ ...flow, steps: [...steps, step] });
    pick(steps.length);
    setTimeout(
      () =>
        document.querySelector(".chosen")?.scrollIntoView({ block: "nearest" }),
      0,
    );
  }
  function change(f) {
    setFlow(f);
    mark(true);
    setResume(null);
    notice("");
  }
  function patch(obj) {
    change({
      ...flow,
      steps: steps.map((v, i) => (i === selected ? { ...v, ...obj } : v)),
    });
  }
  function open(f = blank(), key = 0) {
    setFlow(f);
    setId(key);
    mark(false);
    pick(0);
    notice("");
    setResume(null);
    showHistory(false);
  }
  function prompt(title, body, action, go = "Continue") {
    confirm({ title, body, action, go });
  }
  function switchTo(f?, key?) {
    if (dirty)
      prompt(
        "Discard unsaved changes?",
        "Save first if you want to keep this draft.",
        () => open(f, key),
        "Discard",
      );
    else open(f, key);
  }
  async function save(copy = false) {
    try {
      const next = copy ? { ...flow, name: flow.name + " copy" } : flow;
      const key = await lib("save", copy ? 0 : id, next);
      setId(key);
      setFlow(next);
      mark(false);
      notice("Saved on this PC");
      await refresh();
    } catch (e) {
      report(e);
    }
  }
  async function run(
    op: string,
    start = 0,
    count = steps.length,
    scheduled?: Flow,
  ) {
    const snapshot = scheduled || {
      ...flow,
      steps: steps.slice(start, start + count),
    };
    try {
      notice("");
      status({ op, message: "Preparing…" });
      await session(op, snapshot);
      for (;;) {
        await new Promise((done) => setTimeout(done, 140));
        const v = await session("poll");
        if (!v.done) {
          status({ ...v, op });
          continue;
        }
        if (v.steps?.length) {
          const next =
            op == "pick" && s
              ? steps.map((it, i) =>
                  i === selected ? { ...v.steps[0], timeout: it.timeout } : it,
                )
              : [...steps, ...v.steps];
          change({ ...flow, steps: next });
          pick(op == "pick" ? selected : steps.length);
        }
        if (op == "run" && !scheduled) {
          const next = start + v.index;
          setResume(
            !web &&
              !structured &&
              !v.ok &&
              next < steps.length &&
              start + count === steps.length
              ? next
              : null,
          );
          pick(Math.min(steps.length - 1, next));
          await refresh();
        }
        notice(
          (v.ok ? "" : "Stopped · ") +
            v.message +
            (v.logged === false ? " · History unavailable" : ""),
        );
        break;
      }
    } catch (e) {
      report(e);
    } finally {
      status(null);
    }
  }
  function record(op = "record") {
    prompt(
      op === "pick" ? "Pick a replacement" : "Record actions",
      <>
        <p>
          Switch to one application within four seconds. Click a supported
          control or point at it and press F8. Use F8 for controls that
          disappear on click.
        </p>
        <p>
          Text fields become empty inputs. Enter values here after recording.
          Never use sensitive fields.
        </p>
        <b>F9 pause · F10 finish · Esc stop</b>
      </>,
      () => run(op),
      op === "pick" ? "Pick target" : "Start recording",
    );
  }
  function play(index = 0, n = steps.length) {
    const part = steps.slice(index, index + n);
    if (part.some((t) => ["Fill", "VerifyFile"].includes(t.action) && !t.value))
      return notice("Enter values for all input and file steps.");
    prompt(
      "Run in " + exe(part[0]) + "?",
      <>
        <p>
          {web
            ? "An isolated Edge window will open and close after the run. Check all URLs and actions."
            : "Switch to the intended window within four seconds. Review the sequence before continuing."}
        </p>
        <ol start={index + 1}>
          {part.map((t, i) => (
            <li key={i}>
              {titles[t.action]} ·{" "}
              {t.action === "VerifyFile" ? t.value : targetName(t)}
            </li>
          ))}
        </ol>
        <b>F9 pause · Esc stop</b>
      </>,
      () => run("run", index, n),
      "Run now",
    );
  }
  function move(delta: number) {
    const v = steps.slice();
    v.splice(selected, 1);
    if (delta) v.splice(selected + delta, 0, s);
    change({ ...flow, steps: v });
    pick(Math.max(0, Math.min(v.length - 1, selected + delta)));
  }
  return (
    <div className="shell">
      <aside>
        <h2>
          <i>▶︎</i> AutoFlow
        </h2>
        <button className="new" onClick={() => switchTo()}>
          ＋ New workflow
        </button>
        <button className="new" onClick={() => switchTo(webFlow())}>
          ＋ Browser workflow
        </button>
        <small>LIBRARY · {data.flows.length}</small>
        <nav>
          {data.flows.map(({ id: k, flow: f }) => (
            <button
              key={k}
              className={!history && id === k ? "active" : ""}
              onClick={() => switchTo(f, k)}
            >
              {alarms.some((a) => a.id === k) ? "◷ " : ""}
              {f.name}
              <span>{f.steps.length}</span>
            </button>
          ))}
          {!data.flows.length && <p>Saved workflows appear here.</p>}
        </nav>
        <button onClick={() => showHistory(!history)}>
          {history ? "← Editor" : "↺  Run history"}
        </button>
        <footer>● Local workspace</footer>
      </aside>
      {history ? (
        <main>
          <header>
            <h2>Run history</h2>
            <button
              onClick={() =>
                prompt(
                  "Clear history?",
                  "This removes all run summaries.",
                  async () => {
                    await lib("clear");
                    await refresh();
                  },
                  "Clear",
                )
              }
            >
              Clear history
            </button>
          </header>
          <article>
            {!data.runs.length && <p>No runs yet.</p>}
            {data.runs.map(([date, result], i) => (
              <div className="row" key={i}>
                <span>{date}</span>
                <b>{result}</b>
              </div>
            ))}
          </article>
        </main>
      ) : (
        <main>
          <header>
            <input
              aria-label="Workflow name"
              className="name"
              value={flow.name}
              onChange={(e) => change({ ...flow, name: e.target.value })}
            />
            {dirty && <span title="Unsaved changes">●</span>}
            <button onClick={() => save()} disabled={!steps.length}>
              Save
            </button>
            <button
              className="primary"
              onClick={() => play()}
              disabled={!steps.length}
            >
              ▶︎ Run
            </button>
          </header>
          <section>
            {!web && (
              <button className="rec" onClick={() => record()}>
                ● Record{steps.length ? " more" : ""}
              </button>
            )}
            <span>
              {steps.length} steps {s ? " · " + exe(s) : ""}
            </span>
            <div className="space" />
            {id > 0 && (
              <>
                <button
                  disabled={dirty}
                  title={dirty ? "Save changes first" : "Manage schedule"}
                  onClick={schedule}
                >
                  {alarm ? "Scheduled" : "Schedule"}
                </button>
                <button onClick={() => save(true)}>Duplicate</button>
                <button
                  onClick={() =>
                    prompt(
                      "Delete workflow?",
                      flow.name,
                      async () => {
                        await lib("delete", id);
                        open();
                        await refresh();
                      },
                      "Delete",
                    )
                  }
                >
                  Delete
                </button>
              </>
            )}
          </section>
          {alarm && (
            <div className="notice">
              Next run · {new Date(alarm.due * 1000).toLocaleString()} ·{" "}
              {alarm.days === 1
                ? "Daily"
                : alarm.days === 7
                  ? "Weekly"
                  : "Once"}
              {dirty ? " · Save to disable" : ""}
            </div>
          )}
          {msg && (
            <div className="notice" role="status">
              {msg}
              {resume !== null && (
                <button onClick={() => play(resume)}>
                  Review from step {resume + 1}
                </button>
              )}
            </div>
          )}
          {!s ? (
            <article className="empty">
              <div className="graphic">
                <em>01</em>──<i>▶︎</i>──<em>02</em>
              </div>
              <h1>Record your first task</h1>
              <p>
                Open the app you want to automate. Start a recording,
                <br />
                switch to its window, then click through the task.
              </p>
              <button className="primary" onClick={() => record()}>
                Start recording
              </button>
              <p>F9 Pause · F10 Finish · Esc Stop</p>
            </article>
          ) : (
            <div className="editor">
              <article>
                <div className="add">
                  <small>SEQUENCE</small>
                  <select
                    aria-label="Add step"
                    value=""
                    onChange={(e) => append(e.target.value)}
                  >
                    <option value="" disabled>
                      ＋ Add step
                    </option>
                    {[
                      ...(web
                        ? webActions
                        : ["IfPresent", "IfText", "VerifyFile"]),
                      ...blocks,
                    ].map((k) => (
                      <option key={k} value={k}>
                        {titles[k]}
                      </option>
                    ))}
                  </select>
                </div>
                {steps.map((item, i) => (
                  <button
                    className={"step " + (selected === i ? "chosen" : "")}
                    key={i}
                    onClick={() => pick(i)}
                  >
                    <em>{i + 1}</em>
                    <div>
                      <b>{titles[item.action]}</b>
                      <p>
                        {item.action === "VerifyFile"
                          ? "Output file"
                          : targetName(item)}
                      </p>
                    </div>
                  </button>
                ))}
                {web ? (
                  <button className="dashed" onClick={() => append("Click")}>
                    ＋ Add browser action
                  </button>
                ) : (
                  <button
                    className="dashed"
                    onClick={() => append("VerifyFile")}
                  >
                    ＋ Verify a new file
                  </button>
                )}
                <p>
                  Use Repeat or If to start a block. Add steps, optional Else
                  for If, then End block. Use {"{{index}}"} for the loop number.
                  Desktop conditions use the selected target.
                </p>
              </article>
              <article key={selected}>
                <small>STEP {selected + 1}</small>
                <h3>{titles[s.action]}</h3>
                {web && !blocks.includes(s.action) && (
                  <>
                    <label>Browser action</label>
                    <select
                      aria-label="Browser action"
                      value={s.action}
                      onChange={(e) => patch(webStep(e.target.value))}
                    >
                      {webActions.map((k) => (
                        <option value={k} key={k}>
                          {titles[k]}
                        </option>
                      ))}
                    </select>
                    {hasSelector(s.action) && (
                      <>
                        <label>CSS selector</label>
                        <input
                          placeholder="#submit"
                          value={s.target.automation_id}
                          onChange={(e) =>
                            patch({
                              target: {
                                ...s.target,
                                automation_id: e.target.value,
                              },
                            })
                          }
                        />
                      </>
                    )}
                  </>
                )}
                {needsValue(s.action) && (
                  <>
                    <label>{valueLabel[s.action]}</label>
                    {s.action === "Press" ? (
                      <select
                        value={s.value}
                        onChange={(e) => patch({ value: e.target.value })}
                      >
                        {[
                          "Enter",
                          "Tab",
                          "Escape",
                          "ArrowDown",
                          "ArrowUp",
                          "Space",
                        ].map((k) => (
                          <option key={k}>{k}</option>
                        ))}
                      </select>
                    ) : (
                      <input
                        aria-label={valueLabel[s.action]}
                        value={s.value}
                        onChange={(e) => patch({ value: e.target.value })}
                      />
                    )}
                    {s.action === "Type" && (
                      <label>
                        <input
                          type="checkbox"
                          checked={!s.prompt}
                          onChange={(e) => patch({ prompt: !e.target.checked })}
                        />{" "}
                        Save this value in plain text
                      </label>
                    )}
                  </>
                )}
                {web && (
                  <p>
                    Use an HTTP(S) address and one unique selector. Downloads go
                    to data/downloads. Do not enter secrets.
                  </p>
                )}
                {!web &&
                  !blocks.includes(s.action) &&
                  s.action !== "VerifyFile" && (
                    <>
                      <label>Target</label>
                      <div className="target">
                        {targetName(s)}
                        <p>
                          {s.target.window_class} · {exe(s)}
                        </p>
                      </div>
                      <div className="row">
                        <button onClick={() => run("highlight", selected, 1)}>
                          Locate in 4s
                        </button>
                        <button onClick={() => record("pick")}>Replace</button>
                      </div>
                      <label>Action</label>
                      <select
                        value={s.action}
                        onChange={(e) =>
                          patch({
                            action: e.target.value,
                            value: "",
                            prompt: e.target.value==="Fill",
                          })
                        }
                      >
                        {[
                          [50004, 50030].includes(s.target.role)
                            ? "Fill"
                            : "Invoke",
                          "Wait",
                          "SaveAs",
                          "IfPresent",
                          "IfText",
                        ].map((k) => (
                          <option key={k} value={k}>
                            {titles[k]}
                          </option>
                        ))}
                      </select>
                    </>
                  )}
                {["Fill", "VerifyFile"].includes(s.action) && (
                  <>
                    <label>
                      {s.action === "Fill" ? "Plain text" : "New file path"}
                    </label>
                    <input
                      value={s.value}
                      placeholder={
                        s.action === "Fill"
                          ? "Enter text"
                          : "C:\\Reports\\sample.txt"
                      }
                      onChange={(e) => patch({ value: e.target.value })}
                    />
                    <label>
                      <input
                        type="checkbox"
                        checked={!s.prompt}
                        onChange={(e) => patch({ prompt: !e.target.checked })}
                      />{" "}
                      Save this value in plain text
                    </label>
                  </>
                )}
                <label>Timeout in seconds</label>
                <input
                  type="number"
                  min="1"
                  max="60"
                  value={s.timeout || ""}
                  onChange={(e) => patch({ timeout: Number(e.target.value) })}
                />
                <div className="row">
                  <button disabled={selected === 0} onClick={() => move(-1)}>
                    ↑
                  </button>
                  <button
                    disabled={selected === steps.length - 1}
                    onClick={() => move(1)}
                  >
                    ↓
                  </button>
                  <button onClick={() => move(0)}>Remove</button>
                  {!web && !structured && (
                    <button onClick={() => play(selected, 1)}>Test step</button>
                  )}
                </div>
              </article>
            </div>
          )}
        </main>
      )}
      {(busy || ask) && (
        <div className="veil">
          <article role="dialog">
            {busy ? (
              <>
                <small>SESSION</small>
                <h3>{busy.paused ? "Paused" : busy.message}</h3>
                <div className="row">
                  {["pick", "record"].includes(busy.op) && (
                    <button onClick={() => session("finish")}>Finish</button>
                  )}
                  <button onClick={() => session("pause")}>
                    {busy.paused ? "Resume" : "Pause"}
                  </button>
                  <button onClick={() => session("stop")}>Stop</button>
                </div>
              </>
            ) : (
              <>
                <h2>{ask.title}</h2>
                <div>{ask.body}</div>
                <div className="row">
                  <button onClick={() => confirm(null)}>Cancel</button>
                  <button
                    className="primary"
                    onClick={() => {
                      confirm(null);
                      Promise.resolve(ask.action()).catch(report);
                    }}
                  >
                    {ask.go}
                  </button>
                </div>
              </>
            )}
          </article>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")).render(<App />);
