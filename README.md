# Alloy

A Windows desktop coding agent for your own projects. Use compatible APIs, ChatGPT through Codex, or Claude through Claude Code. Alloy keeps chats and drafts on your PC.

[![Alloy desktop with Woman and Owl artwork](docs/screenshots/desktop.png)](docs/verification.md)

## Install on Windows x64

1. Quit Harness or Alloy from its top-right menu or its tray menu before upgrading. The two versions use the same local data.
2. Run [Alloy 0.3.2 Setup](https://github.com/goujandev/Harness/releases/download/v0.3.2/Alloy_0.3.2_x64-setup.exe) or [build it locally](#build). Setup installs for the current Windows user. The installer is unsigned, so Windows may show an unknown publisher warning.
3. Existing Harness chats and connections are available automatically. For a new installation open **Settings → Connections**. Save an API key in Windows Credential Manager or select a signed-in subscription client. Fetch models, tick the ones you want, or add an exact ID. See [connection setup and billing](docs/connections.md).
4. Open a folder and pick a model in the composer. **Smart Auto** is the default. **Plan** keeps the agent read-only until you explicitly approve the plan or turn Plan off for your next message.

## Updating Alloy

Alloy 0.3.2 and later check GitHub Releases automatically at startup. Select **Check for Updates** directly above Settings in the left sidebar to check manually. A progress bar appears while an update downloads in the background.

When the button lights up, select **Update & Restart**. Alloy verifies the installer signature and version, saves your drafts and asks before restarting. Finish active tasks, background processes and recordings first. Your chats, settings and connections stay in place.

If you are using 0.3.1 or earlier, install the first updater-enabled release manually once.

### Publishing signed updates

After building and verifying the installer with `npm run test:setup`, run `node tools/prepare-update.mjs` using the original Alloy signing identity. Publish the installer, its `.sha256` and `.sig` files and `latest.json` together in the latest stable GitHub Release, tagged `v` followed by the workspace version. Keep the private signing identity outside the repository and backed up securely. The updater signature is separate from Windows Authenticode signing.

## Using the workspace

- Switch between **Conversations** and **Projects** from the left rail. Project switches keep work running and restore drafts, attachments, reading positions and the last conversation. The dots show activity, unread replies, errors and pending approvals. Activity stays in the app.
- In [Projects](docs/screenshots/projects.png), the checkmark shows the active folder. Hover for the full path. The short location expands when needed to distinguish projects with the same name. During a task, the location gives way to its status. Change a folder’s colour from its row menu.
- Pin, rename or archive chats from the row menu. The project heading menu opens archived chats. Expand **Worked for…** to inspect activity or undo edits. The top-right menu also has Git changes and background processes.
- Choosing a different model in a conversation starts a new chat with the draft and attachments. History stays with its original connection. Use the separate reasoning control to adjust the next model turn in place.
- The context ring shows usage when known. Hover over the cost or allowance for details. API estimates depend on usage reports and prices. Subscription limits appear only when recently reported.
- Click the microphone and speak in English. **Stop** inserts an editable transcript. The **up arrow** transcribes and sends the message. **Esc** discards a take. The [speech engine and models](docs/dictation.md) run locally and come with the installer.
- Attach recordings with **+**, drop them into a chat, or use **@**. Alloy prepares sampled frames and English speech locally. The selected model determines which parts get sent. Click the attachment to review it or seek by frame or transcript.
- Click an image to open it beside the conversation. Drag the divider to resize both panes. Zoom, pan, fit or expand the preview. Project images have a path and a folder button. Generated images returned directly in chat have a **Save image** action. See [images and recordings](docs/media.md).
- **Settings → Appearance** controls artwork, colour, accent and transparency. The bottom-left profile is local. [Artwork preparation](docs/artwork.md) describes the source files and how the dots render at different display scales.
- Closing during a task, pending approval or running background process hides Alloy in the tray. Click the tray icon to restore it. Closing while idle exits. **Quit Alloy** exits even when work is active.

### After resetting this PC

Install Alloy and use **Settings → Backups → Restore backup** before adding credentials on a new PC. Restore replaces the current database. Use your own trusted backup and export a copy of the current data first. The backup includes chats, images, drafts, saved approvals, settings, server definitions and file recovery snapshots. Keep separate copies of the projects and original videos. Backups preserve extracted frames and transcripts. Playback of the original recording requires its local reference on the same PC. Credentials in Windows Credential Manager and session-only grants stay out of the backup. Sign in to your CLIs and re-enter API and MCP keys on the new device.

## Build

Use Windows x64, Node 24 or newer, PowerShell 7, Rust with the MSVC toolchain and Visual Studio Build Tools with the C++ workload. WebView2 is required at runtime.

```powershell
npm ci
npm run build:installer
```

The installer is written to `target\release\bundle\nsis`. The build verifies the bundled speech and video assets before packaging. The artwork and notices are already prepared. After changing sources or runtime dependencies use `npm run prepare:art` or `npm run prepare:notices` as appropriate.

For development, `npx tauri dev` runs the app with live reload. `HARNESS_DATA` changes the database and local recording reference folder. It does not isolate Windows credentials. The Windows suite below uses a separate application identity, test credentials, synthetic microphone input and an isolated WebView2 profile.

## Test

```powershell
npm test
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets
npm run test:windows
npm run build:installer
npm run test:setup
```

The browser suites use installed Chrome in a temporary profile. The setup test checks the actual release payload and installs and uninstalls an isolated copy using a unique Windows registration. See [verification notes](docs/verification.md) for the scope of the checks and the separate local CLI tests.

The following optional live API test uses the saved key and incurs charges.

```powershell
cargo test -p harness-core --test api_live -- --ignored
```

## Layout

| Path | What it holds |
| --- | --- |
| `crates/core` | Agent loop, API and CLI adapters, tools, permissions, MCP and storage |
| `src-tauri` | Window, tray, offline speech and video, bundled resources and desktop commands |
| `ui` | Svelte interface. Design tokens are at the top of `ui/app.css` |

## Approval modes

Select the shield next to **Plan** before sending a message or during a chat. The mode applies to that chat until you quit Alloy. Choose **Smart Auto**, **AI Review** or **Ask** as the default in **Settings → Permissions**. Switching modes affects future actions. It leaves pending questions and running processes alone.

- **Ask** lets you review file changes and actions without saved approvals.
- **Smart Auto** is the default. It handles routine project reads, simple directory listings and common Git checks internally. It can create source and text files or insert text while preserving the original content. It asks before removals, replacements, sensitive file changes, installs, builds, tests, background jobs, shell execution and external calls. Each approval is for one action. Saved rules are ignored. Start any needed MCP servers yourself in Settings.
- **AI Review** uses Smart Auto’s local checks, then sends eligible requests to an independently selected reviewer. Each decision applies to one action. Saved approval rules are ignored.
- **Auto edits** allows all project file edits, including rewrites. Other actions use the same rules as Ask.
- **Full Access** is available for any model after explicit confirmation for that chat. It allows commands, installations, deletions, reads outside the project, web requests and enabled tools without asking. It has your Windows permissions. Plan remains read-only. Full Access cannot become the default and is cleared on app exit.

Smart Auto recognizes simple forms of `Get-Location`, `Get-ChildItem`, `Get-Content` and `Test-Path`. It can read Git status, branch, HEAD and diffs in ordinary project-root repositories, excluding submodules. Results use Alloy formatting and may be shortened. Unsupported commands go to approval. **Plan** still blocks commands and edits.

### Set up AI Review

In **Settings → Permissions**, choose a reviewer model and its reasoning effort. You can use an enabled API model, ChatGPT subscription or Claude subscription. Select **AI Review** from the shield menu for one chat, or set it as your default. Choose a reviewer you trust and use a different model from the working model. Disabling or removing the reviewer clears the selection. You must select it again to resume automatic reviews.

The reviewer receives your current task text, recent tool names and success flags, and the proposed action or file diff. It has no tools and cannot grant ongoing permissions. Review requests may use your subscription allowance or incur API charges. Expand chat activity to inspect decisions, reasons, reported usage and estimated costs.

Eligible requests include limited source replacements, simple inspection commands and some web requests. Project scripts, builds, tests, installs, destructive commands, external tools and external folder grants still require your direct approval. Alloy asks you if the reviewer is missing, unavailable, uncertain, returns an invalid response or takes longer than 30 seconds.

A reviewer can make mistakes. Only select a connection you trust with project content. Local checks for sensitive data cannot identify every possible secret.

### Read another folder in Smart Auto or AI Review

Give the agent the local folder path. When **Read outside the project** appears, choose **Allow once** or tick **Allow read access to this folder for this session** and choose **Allow for session**. Check the displayed folder first. A file request offers its containing folder. Whole drives cannot receive a session grant.

The grant covers that folder and its subfolders for this chat, including searches, file and image reads, and supported directory and file inspection commands. It gives no write access or permission to run PowerShell. A **Run command** prompt still requires separate approval. Revoke a folder in **Settings > Permissions**. Changing permission mode or quitting Alloy clears the grant. It is never saved to the database or backups.

Approving a command gives that command and its child processes your Windows permissions. Check scripts before running them, especially if a build or watcher can run edited code.

## Good to know

- Chats are in `%LOCALAPPDATA%\com.harness.desktop\harness.db`.
- **Undo task** restores files the agent edited. It cannot undo what commands or MCP servers did.
- The direct edit tools stay inside the project. PowerShell commands and MCP servers run with your Windows permissions and can affect other folders.
- MCP servers start with the first eligible task or when started manually. Plan never starts a server. Smart Auto and AI Review require you to start servers in Settings. Quitting Alloy stops them.
- Costs use the prices in **Settings → Connections**. A reply you stop early may be estimated.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+K or Ctrl+F | Search chats, projects and actions |
| Ctrl+N, Ctrl+O | New chat, open folder |
| Ctrl+, | Settings |
| Ctrl+B, Ctrl+J | Sidebar, changes |
| Ctrl+. | Stop |
| Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Zoom in, zoom out, restore 100% |
| Esc | Cancel dictation, close a preview or dismiss a dialog |
| Alt+Left, Alt+Right or mouse Back and Forward | Navigate across chats and projects |
| Alt+A, Alt+R | Approve, reject |
| Enter, Shift+Enter | Send, new line |
| @ | Find and attach a project file |
