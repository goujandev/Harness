# Alloy 0.3.1 for Windows x64

Verified on 31 December 2026 with disposable projects and test credentials. The existing installation, project history and saved keys were left in place.

## Windows installer

[Alloy_0.3.1_x64-setup.exe](https://github.com/goujandev/Harness/releases/download/v0.3.1/Alloy_0.3.1_x64-setup.exe) · [SHA-256 file](https://github.com/goujandev/Harness/releases/download/v0.3.1/Alloy_0.3.1_x64-setup.exe.sha256)

The per-user installer is unsigned and weighs 94.57 MiB (99,162,398 bytes). Its SHA-256 digest is `934e2f9339689fd1029de1ebbe51671d3099bfc76670d9a06792276af5ded9c6`. Quit previous versions of Harness or Alloy before starting the new app. They share the original local database and credential names.

The [archive check](../tests/installer.mjs) extracted all 19 files from the production package and compared them with the release build. It used the extracted FFmpeg tools to identify an MP4 and decode a frame and speech. The packaged x64 engine transcribed the speech fixture offline using the bundled models.

The [Windows setup test](../tests/setup.windows.ps1) ran installation and removal with the generated NSIS script, the verified release files, a temporary product name, bundle ID and registry key. Shortcuts and automatic launch were disabled. It checked the Alloy product name and publisher, verified all 19 installed files by hash, checked Windows registration and confirmed the uninstaller removed the application, resources and registration. The check leaves the existing installation alone and does not cover an in-place upgrade.

All ten icon sizes matched the Alloy artwork in both the installer and the app. The isolated NSIS build reported warning 6040 for the unused legacy translation `choowHowToInstall`. The English translation supplies `chooseHowToInstall`, which the reinstall page reads first.

## Rendered application

[Woman & Owl](screenshots/desktop.png) · [Lady Maria](screenshots/lady-maria.png) · [Conversation](screenshots/conversation.png) · [Appearance](screenshots/appearance.png) · [Projects](screenshots/projects.png) · [Image preview](screenshots/preview.png) · [Recording](screenshots/video.png)

The first five images show the production interface in a browser with synthetic conversations. The image preview and video shots come from the native test build with local fixtures. Example conversations and balances, test profiles and the sample recording stay out of the installer.

At 1240 × 820 the rail and list measure 308 px together. The composer measures 593 px across a 932 px pane, centred within a fraction of a pixel and 10 px above the bottom. At 1967 × 1182 the proportions are 24.85% and 63.6%, with a 16 px bottom gap. Compact checks included 720 × 480, a tall 870 × 1040 window and the effective 450 × 300 view at maximum zoom. Browser checks covered rendering at 100%, 125%, 150% and 200%. Windows WebView2 ran at 100% and 125% with acrylic available. Zoom persistence and reset were exercised across display scales.

## Test record

| Check | Result |
| --- | --- |
| `npm test` | Zero Svelte and TypeScript errors or warnings. The production build, 18 unit tests and conversation, dictation and desktop browser suites passed. |
| `cargo test --locked --offline --workspace --no-fail-fast` | 125 passed. Seven opt-in tests were skipped by this command. |
| `cargo test --locked --offline -p harness-core --lib cli:: -- --ignored` | Four more tests passed against installed Codex and Claude clients with temporary configuration and local responses, including the Codex image result. |
| [Local recordings test](media.md) | The fifth opt-in check passed against two OBS recordings with speech in 0.3.0. This sidebar update uses the same media code. Both were processed locally, with twelve frames each. |
| `cargo clippy --locked --offline --workspace --all-targets` | Completed without warnings. |
| `npm run test:windows` | Passed in Tauri with a temporary database, isolated WebView2 profile, in-memory credentials and local API. |
| `npm run build:installer` | Verified speech and video resources and built the Windows x64 NSIS release. |
| `npm run test:setup` | Verified the release archive, offline tools, isolated installation and uninstallation. |
| `git diff --check` | Passed. |

## Behaviour checked

- The project selector was exercised at 720, 810, 980, 1110, 1240, 1366, 1440 and 1920 px. Checks included short parent labels, access to the full path, same-named checkouts, active state, working and approval indicators, folder colours, hover actions and room for the menu. On Windows, switching away from a project waiting for approval kept its status visible.
- A pre-redesign database opened with its chat, exact model ID and effort intact. Project switching and restart retained drafts, attachments, custom colours, profile and model selections. Back and forward navigation worked with keyboard and mouse buttons.
- The thread restored both a 480-row conversation and offsets within a tall historical code block. Streaming, disclosure groups, Markdown, undo and private reasoning filtering were exercised.
- Smart Auto allowed a scoped external folder read, reused it, created a project file and asked before replacement. A declined edit preserved the file. Other tests included directory listings, deletion and installation prompts, saved rules, out-of-scope paths and junctions. Revoking a grant removed it.
- An explicit Full Access choice allowed a harmless local command without a prompt. Both a new chat and the original chat after restart returned to Smart Auto. Plan rejected a write, stayed read-only on a follow-up and returned to regular permissions on approval.
- A pending approval survived a project switch and both native and in-app close to tray. Keyboard approval was blocked behind panels and popovers. The test exercised explicit Quit and normal idle close. Undo detected a newer manual change and respected cancellation. A second undo correctly removed a newly created test file.
- The model picker was checked for opt-in discovery, exact IDs, custom labels and logos, separate reasoning, usage gaps, mixed API costs and expired allowance readings. Switching models carried an unsent image and draft to a new chat. A simulated HTTP 401 produced a recoverable error without showing the key. An unavailable subscription did not fall back to a paid API.
- Backup export and restore covered database state, failure rollback, credentials bound to different endpoints and protection against replacing the open database.
- The Windows test build supplied prerecorded speech to the native dictation controls. Stop inserted editable text, and the send arrow sent one message. Cancellation, changed drafts, silence and noise were exercised separately.
- A local API fixture requested an SVG in a temporary project, then returned PNGs in streamed and complete JSON replies. Inline pictures, file locations, reopening a preview, split resizing, keyboard controls, zoom, expansion and chat reload were checked.
- The video suite covered dropping a clip, cancellation, attaching through @, local sampling and transcription, playback, forced conversion for compatibility, seeking by frame and timestamp, chat reload and inspecting the model request. The local path and playback key stayed out of the request. Text-only and vision payloads were tested separately.

## Boundaries

The remaining two opt-in tests would use a billable API and were left off. Live signed-in generations and real account allowances were not exercised. See [connection verification](connections.md) for client versions and sources. The default physical microphone and its Windows privacy settings were untouched. [English dictation](dictation.md) runs locally. Windows translucency and video playback depend on the machine. The [artwork notes](artwork.md) identify where controls in the reference concealed part of the original illustration.
