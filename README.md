# AutoFlow

An offline Windows 11 x64 desktop recorder for standard Windows UI Automation controls. Use disposable test data while evaluating it.

## Run

Extract the complete portable ZIP to a writable local folder. Open AutoFlow.exe. Keep runtime/ beside the executable. The app creates data/ for its local database and WebView profile. Close AutoFlow before moving the folder or copying data/ to an updated build.

1. Open a test app. Select **Start recording** in AutoFlow and switch to the target during the four-second countdown.
2. Click an editable field and a button. Use F8 while pointing at a control to record it without pressing it. For transient controls, prefer F8. F9 pauses or resumes. F10 finishes. Esc interrupts a session. Return to AutoFlow to review.
3. Enter the field text in the editor. AutoFlow does not capture the characters you type. Leave the plain-text storage box unchecked to supply a new value each time. Check every action and remove any unnecessary steps. Give the workflow a name and save.
4. Select **Run**, review the actions, then switch to the correct window during the countdown. AutoFlow selects the foreground window at the end of the countdown. Repeat after moving or resizing that window.

Use tests/fixture.ps1 with Windows PowerShell in STA mode for a harmless sample form. Its Save button only writes files during the automated test.

## Limits

- Desktop mode supports one foreground application and its same-process owned dialogs. Different windows of one class can expose identical controls. Verify the intended window before replay.
- Supports identifiable buttons and menu items with Invoke, fields with writable Value, a Ctrl+Shift+S shortcut, waiting for a target and checking for a newly created local file. Verify file checks existence. The application does not prove the business outcome of a button click. Use an explicit checkpoint.
- The recorder samples clicks and the supported shortcut. Very brief clicks, disappearing controls, custom canvases, browser pages and some rich text editors may be missed or unsupported. Review every step. No arbitrary shell commands or image matching.
- An error stops dispatch. Check the application before retrying a step. An operation already sent cannot be undone. A stalled UI Automation provider may delay the return to the editor.
- Storage is local and unencrypted. Button labels, executable paths and explicitly saved text can be private. Keep data/ private. Never use passwords, OTPs, financial actions or destructive workflows.
- The Windows build includes a fixed Microsoft WebView2 runtime. Update it with the application. No account, Python or separate Node installation is required.

## Development

Use Rust 1.101 MSVC, Windows build tools and Node 22. Run npm ci, npm run build, cargo test --locked and cargo build --locked --release --features gui. The default Rust build is the console inspector. Use inspect, find, scan or match with --help for syntax. The Windows tests open a temporary WPF window and verify file writes using synthetic values only.

The portable workflow downloads and checks a pinned Microsoft runtime, creates a ZIP and SHA-256 file, then starts the extracted program before and after moving it. The ZIP is unsigned. Source is MIT licensed. Third-party components retain their own terms.

## Why no screenshot fallback in this build?

In a small local experiment, a browser canvas drew a custom button with no accessible button role. OpenCV template matching at a 0.92 threshold found the moved button at its original scale. At 125% scale the peak score fell to 0.524. Two identical buttons produced two perfect matches. These synthetic examples do not establish safe automatic targeting. This build stops on unsupported controls and stores no screenshots.

## Release handling

CI builds on pull requests and on main. A merge into main with the exact marker `[publish-vX.Y.Z]` matching the version in tauri.conf.json publishes a tested portable ZIP as the latest GitHub Release. Match the Cargo package version and update RELEASE.md before merging. Other merges do not publish.

[Latest version and downloads](https://github.com/sanjeevnode/autoflow/releases/latest)

## Browser workflows

Select **Browser workflow** and enter a full HTTP or HTTPS address. Add actions with **Add step**. Use a single CSS selector, such as `#search`, for each control. Choose **Fill web field** and supply the search term. Then add **Click** on `button[type=submit]` and **Wait for control** on a result. Use **Verify text** to require a substring of visible text. **Select option** takes an option value. **Switch tab** counts HTTP(S) tabs starting at 1. For a **Download file** step choose a clickable download control. PDFs, CSV, XLSX, TXT, JSON, PNG and JPEG files go into data/downloads with unique filenames.

The browser module uses Playwright in a dedicated Microsoft Edge session. Each run starts empty and closes at the end. Open tabs, cookies and logins from your usual profile are not reused. Browser steps are configured manually. Password, file and OTP fields are unsupported. Never put credentials in URLs or values. Use a trusted site. The app includes the Node runtime. Browser workflows require Microsoft Edge, and external sites require network access. Desktop automation remains local.

## Loops and decisions

Use **Add step** to append a Repeat, If, Else or End. Reorder steps with the arrows. Desktop conditions inherit the currently selected target. Browser conditions take a selector. If available tests the current state immediately. If text contains checks for a substring. Else is optional. Close every If and Repeat with End. Example sequence for a local web form:

1. Open URL.
2. Repeat 3 times.
3. If available on `#row-{{index}}`.
4. Click `#row-{{index}}`.
5. Else.
6. Wait for control on `#fallback`.
7. End block.
8. End block.

The loop index starts at 1 and refers to the innermost loop. Bounds are 100 repeats per block, 8 levels and 1,000 expanded instructions per run. Invalid blocks fail before dispatch. Run a complete browser or structured workflow from its first step.

## Scheduled runs

Save a workflow and choose **Schedule**. Select a local time and Once, Daily or Weekly. Scheduled runs do not request confirmation again. Inputs must have saved values. Saving a changed workflow disables the schedule. To cancel manually, open **Scheduled** and choose **Disable schedule**. Keep the app open, the PC awake and the session unlocked. For desktop runs keep the intended window in front. If busy, asleep or closed for over one minute past the due time, AutoFlow skips that occurrence and records a missed run on the next check. No system service is installed.

For development, copy node.exe and the playwright-core package into the browser folder as shown in scripts/portable.ps1. CI tests a local HTTP fixture with Edge before packaging and again from the extracted ZIP.
