const { create } = require(
  process.env.PORTABLE_WORKER || "../browser/worker.cjs",
);
const assert = require("node:assert/strict");
const http = require("node:http");
const fs = require("node:fs/promises");
const server = http.createServer((req, res) => {
  if (req.url === "/file") {
    res.setHeader("Content-Disposition", "attachment; filename=report.csv");
    return res.end("sample");
  }
  res.setHeader("Content-Type", "text/html");
  res.end(
    '<input id="note"><input id="secret" type="password"><select><option value="a">first</option><option value="b">second</option></select><button onclick="document.querySelector(\'p\').textContent=document.querySelector(\'input\').value+document.querySelector(\'select\').value">Go</button><p>idle</p><a href="/file">Download</a><a id="tab" target="_blank" href="/next">Next</a>',
  );
});
async function test() {
  const folder = await fs.mkdtemp(
    require("node:path").join(require("node:os").tmpdir(), "af-download-"),
  );
  const runner = await create(
    process.env.TEST_BROWSER
      ? { executablePath: process.env.TEST_BROWSER, headless: true }
      : { channel: "msedge", headless: true },
    folder,
  );
  const act = (action, css = "", value = "") =>
    runner.step({ action, target: { automation_id: css }, value, timeout: 4 });
  try {
    await assert.rejects(act("Navigate", "", "file:///tmp/private"));
    await act("Navigate", "", "http://127.0.0.1:" + server.address().port);
    await act("Wait", "#note");
    await act("Type", "#note", "hello");
    await act("Press", "#note", "Tab");
    await act("Select", "select", "b");
    await act("Click", "button");
    await act("ExpectText", "p", "hellob");
    assert.equal(await act("IfPresent", "#missing"), false);
    assert.equal(await act("IfText", "p", "hellob"), true);
    await assert.rejects(act("IfPresent", "input"), /Ambiguous/);
    await assert.rejects(act("Type", "#secret", "ignored"), /Protected/);
    await act("Download", 'a[href="/file"]');
    const [name] = await fs.readdir(folder);
    assert.equal(
      await fs.readFile(require("node:path").join(folder, name), "utf8"),
      "sample",
    );
    await act("Click", "#tab");
    await act("SwitchTab", "", "2");
    await act("ExpectText", "p", "idle");
    console.log("Browser workflow passed");
  } finally {
    await runner.close();
    await fs.rm(folder, { recursive: true, force: true });
  }
}
server.listen(0, "127.0.0.1", () =>
  test()
    .catch((e) => {
      console.error(e);
      process.exitCode = 1;
    })
    .finally(() => server.close()),
);
