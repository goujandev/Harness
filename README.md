# Harness

A private Windows desktop coding agent. It reads, edits and runs commands in a folder you choose, and asks before changing anything.

## Install

1. Build the installer (below) or use one you kept.
2. Run `Harness_<version>_x64-setup.exe`. It installs for your user only, with no admin prompt. Windows may warn that the publisher is unknown, because the installer is not signed.
3. Open **Settings > Models** and paste your NEAR AI key. It is stored in Windows Credential Manager.

### After resetting this PC

Install as above, add your keys again, then use **Settings > Backup > Restore backup**. Backups hold chats, images and settings. They never hold keys, so MCP server keys must be entered again too.

## Build

Needs Node 24 or newer, Rust, and Visual Studio Build Tools with the C++ workload.

```powershell
npm install
npx tauri build
```

The installer is written to `target\release\bundle\nsis`.

For development, `npx tauri dev` runs the app with live reload. Set `HARNESS_DATA` to a folder to keep test chats apart from your real ones.

## Test

```powershell
cargo test -p harness-core
```

The live API tests cost a fraction of a cent and use the saved key:

```powershell
cargo test -p harness-core --test api_live -- --ignored
```

## Layout

| Path | What it holds |
| --- | --- |
| `crates/core` | All logic: agent loop, API, tools, permissions, MCP, storage |
| `src-tauri` | The window, and commands that connect the UI to the core |
| `ui` | Svelte interface. Design tokens are at the top of `ui/app.css` |

## Good to know

- Chats are in `%LOCALAPPDATA%\com.harness.desktop\harness.db`.
- **Undo task** restores files the agent edited. It cannot undo what commands or MCP servers did.
- File tools stay inside the open folder. Commands you approve, and MCP servers, are ordinary programs and do not.
- MCP servers start with the first task that can use them, and stop when Harness closes.
- Costs come from the prices in **Settings > Models**. A reply you stop early is estimated.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+K | Command palette |
| Ctrl+N, Ctrl+O | New chat, open folder |
| Ctrl+B, Ctrl+J | Sidebar, changes |
| Ctrl+. | Stop |
| Alt+A, Alt+R | Approve, reject |
