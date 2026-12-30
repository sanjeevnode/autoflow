import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import "./style.css";
type Step = {
  target: {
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
const titles = {
  Invoke: "Press button",
  Wait: "Wait for control",
  SaveAs: "Save as  ·  Ctrl Shift S",
  Fill: "Fill field",
  VerifyFile: "Check new file",
};
const targetName = (s: Step) => s.target.label || s.target.automation_id;
const exe = (s: Step) => s?.target.executable.split("\\").pop();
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
  const report = (e) => notice(String(e));
  async function refresh() {
    setData(await lib("list"));
  }
  useEffect(() => {
    refresh().catch(report);
  }, []);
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
  async function run(op: string, start = 0, count = steps.length) {
    const snapshot = { ...flow, steps: steps.slice(start, start + count) };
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
        if (op == "run") {
          const next = start + v.index;
          setResume(
            !v.ok && next < steps.length && start + count === steps.length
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
          Switch to the intended window within four seconds. This will change
          the application. Check the order and any previous actions before
          continuing.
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
        <small>LIBRARY · {data.flows.length}</small>
        <nav>
          {data.flows.map(({ id: k, flow: f }) => (
            <button
              key={k}
              className={!history && id === k ? "active" : ""}
              onClick={() => switchTo(f, k)}
            >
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
            <button className="rec" onClick={() => record()}>
              ● Record{steps.length ? " more" : ""}
            </button>
            <span>
              {steps.length} steps {s ? " · " + exe(s) : ""}
            </span>
            <div className="space" />
            {id > 0 && (
              <>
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
                <small>SEQUENCE</small>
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
                <button
                  className="dashed"
                  onClick={() => {
                    change({
                      ...flow,
                      steps: [
                        ...steps,
                        { ...s, action: "VerifyFile", prompt: true, value: "" },
                      ],
                    });
                    pick(steps.length);
                  }}
                >
                  ＋ Verify a new file
                </button>
              </article>
              <article key={selected}>
                <small>STEP {selected + 1}</small>
                <h3>{titles[s.action]}</h3>
                {s.action !== "VerifyFile" && (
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
                          prompt: true,
                        })
                      }
                    >
                      {[
                        [50004, 50030].includes(s.target.role)
                          ? "Fill"
                          : "Invoke",
                        "Wait",
                        "SaveAs",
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
                  <button onClick={() => play(selected, 1)}>Test step</button>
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
