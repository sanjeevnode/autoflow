# AutoFlow

Windows 11 x64 · Rust · Offline desktop automation in development

This first build is a **read-only control inspector**. It saves a description of one control and finds its current screen rectangle again after the window moves. Recording and playback are still planned. There are no input hooks, screenshots or network requests in this build.

## Try the inspector

Build with Rust 1.89 and MSVC build tools using `cargo build --release --locked`, or extract the Windows inspector artifact from a successful GitHub Actions run. Run these commands from the project or extracted folder.

1. In Windows PowerShell, open the sample window with `powershell -STA -File .\tests\fixture.ps1`. The Save button does nothing.
2. In another PowerShell window run the commands below one at a time. During each four-second countdown, switch back to the sample window. For inspect, hover over Save without clicking it.

```powershell
$exe = ".\target\release\autoflow.exe"
& $exe inspect save.json
# Move and resize the fixture, then switch back to this terminal.
& $exe find save.json
```

Expect the same target and a different rectangle. Select **Show duplicate Save button** and repeat find. Both buttons have the same identifier and name. Expect an ambiguity error and exit code 1. Hide the duplicate and retry. Close and reopen the fixture to check that saved selectors survive a process restart.

## Commands

| Command | Result |
| --- | --- |
| inspect [new-file.json] | Prints the unique control under the pointer. Optionally writes its selector to a new file. Existing files are never overwritten. |
| find file.json | Resolves that selector in the foreground window. Never clicks. |
| scan | Prints supported controls in the foreground window as a JSON array. |
| match file.json list.json | Tests a selector against saved scan output on any operating system. Save JSON as UTF-8 without a BOM. |

Diagnostics go to stderr. A successful lookup returns JSON on stdout with a rectangle ordered left, top, right, bottom. Missing, ambiguous, offscreen or disabled matches stop with a nonzero exit code.

## Limits and privacy

The user selects the foreground window. AutoFlow checks executable path, window class, control type, automation ID and label. Two windows of the same class in one application may match the same selector. Verify which window is active. Names and IDs can change across versions or languages.

The inspector supports buttons, checkboxes, radio buttons, menu items and identifiable edit/document controls. It skips protected controls and omits edit/document labels. It never requests text values. Paths, automation IDs and button labels may contain private information. Use test data and keep generated JSON private. Complex windows or unresponsive UI Automation providers can slow or block inspection. Ctrl+C cancels the command.

## Verification

Run `cargo test --locked` for the portable matching tests. On Windows this also opens a temporary WPF fixture and checks the live Save and filename controls before and after moving and resizing the test window. On a Windows desktop run the fixture above, then try a blank Notepad window and its Save As dialog. Inspect the editor, file name field and Save button individually. Record unsupported controls as failures. A successful build alone cannot verify desktop behaviour.

MIT licensed. See [LICENSE](LICENSE).
