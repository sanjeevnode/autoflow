// Only built-in workflow actions. Pages have no bridge to the desktop app.
const { chromium } = require("playwright-core");
const readline = require("node:readline");
const path = require("node:path");
const fs = require("node:fs/promises");
const crypto = require("node:crypto");
class Stop extends Error {}
function http(raw) {
  const url = new URL(raw);
  if (
    !["http:", "https:"].includes(url.protocol) ||
    url.username ||
    url.password
  )
    throw new Stop("Use an HTTP or HTTPS URL without embedded credentials");
  return url.href;
}
async function create(
  options = { channel: "msedge", headless: false },
  folder = path.join(__dirname, "..", "data", "downloads"),
) {
  const browser = await chromium.launch({
    ...options,
    args: [
      "--disable-background-networking",
      "--no-first-run",
      "--disable-sync",
    ],
  });
  const ctx = await browser.newContext({
    acceptDownloads: true,
    serviceWorkers: "block",
  });
  await ctx.route("**/*", (route) =>
    /^https?:/i.test(route.request().url()) ? route.continue() : route.abort(),
  );
  let page = await ctx.newPage();
  async function step({ action, target, value, timeout }) {
    const ms = timeout * 1000;
    if (action === "Navigate") {
      await page.goto(http(value), {
        waitUntil: "domcontentloaded",
        timeout: ms,
      });
      return true;
    }
    if (action === "SwitchTab") {
      const n = Number(value);
      if (!Number.isInteger(n) || n < 1)
        throw new Stop("Enter a tab number starting at 1");
      const end = Date.now() + ms;
      // Edge may open an internal Downloads tab. Only count real HTTP(S) pages.
      const webTab = () =>
        ctx.pages().filter((p) => /^https?:/i.test(p.url()))[n - 1];
      while (!webTab() && Date.now() < end)
        await new Promise((r) => setTimeout(r, 100));
      page = webTab();
      if (!page)
        throw new Stop(
          "Web tab was not opened (" +
            ctx
              .pages()
              .map((p) => new URL(p.url()).protocol)
              .join(", ") +
            ")",
        );
      // Edge exposes a new tab while its document is still about:blank.
      await page.waitForURL(/^https?:/i, {
        waitUntil: "domcontentloaded",
        timeout: Math.max(1, end - Date.now()),
      });
      http(page.url());
      await page.bringToFront();
      return true;
    }
    http(page.url());
    const css = target.automation_id.trim();
    if (!css || css.includes(">>")) throw new Stop("Use one CSS selector");
    const el = page.locator("css=" + css);
    if (action === "IfPresent" || action === "IfText") {
      if ((await el.count()) > 1) throw new Stop("Ambiguous selector");
      if (!(await el.isVisible())) return false;
      return (
        action === "IfPresent" ||
        (await el.innerText({ timeout: ms })).includes(value)
      );
    }
    await el.waitFor({ state: "visible", timeout: ms });
    if ((await el.count()) !== 1) throw new Stop("Select a unique element");
    if (
      ["Type", "Press"].includes(action) &&
      (await el.evaluate((e) =>
        e.matches(
          "input[type=password],input[autocomplete=one-time-code],input[type=file]",
        ),
      ))
    )
      throw new Stop("Protected input skipped");
    switch (action) {
      case "Wait":
        break;
      case "Click":
        await el.click({ timeout: ms });
        break;
      case "Type":
        await el.fill(value, { timeout: ms });
        break;
      case "Select":
        await el.selectOption({ value }, { timeout: ms });
        break;
      case "Press":
        if (
          !["Tab", "Enter", "Escape", "ArrowDown", "ArrowUp", "Space"].includes(
            value,
          )
        )
          throw new Stop("Unsupported key");
        await el.press(value, { timeout: ms });
        break;
      case "ExpectText":
        if (!(await el.innerText({ timeout: ms })).includes(value))
          throw new Stop("Expected visible text was missing");
        break;
      case "Download": {
        const [d] = await Promise.all([
          page.waitForEvent("download", { timeout: ms }),
          el.click({ timeout: ms }),
        ]);
        const filename = path
          .basename(d.suggestedFilename())
          .replace(/[^a-zA-Z0-9._-]/g, "_");
        if (!/\.(pdf|csv|xlsx|json|txt|png|jpe?g)$/i.test(filename))
          throw new Stop("Unsupported download type");
        await fs.mkdir(folder, { recursive: true });
        await d.saveAs(path.join(folder, crypto.randomUUID() + "-" + filename));
        break;
      }
      default:
        throw new Stop("Unknown browser action");
    }
    return true;
  }
  return { step, close: () => browser.close() };
}
async function main() {
  const input = readline.createInterface({ input: process.stdin });
  let runner;
  input.on("close", () => runner?.close().catch(() => {}));
  for await (const line of input) {
    try {
      runner ??= await create();
      const ok = await runner.step(JSON.parse(line));
      console.log(ok ? "yes" : "no");
    } catch (e) {
      console.log(
        e instanceof Stop
          ? e.message
          : runner
            ? "Browser action failed. Check the page, selector and timeout."
            : "Could not start Microsoft Edge.",
      );
    }
  }
  await runner?.close();
}
if (require.main === module) main().catch(() => (process.exitCode = 1));
module.exports = { create };
