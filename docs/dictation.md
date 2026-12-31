# Offline dictation on Windows

Select the microphone in the composer and speak in English. The timer and level bars show when the microphone is active. Select the red stop control to review or edit the transcript, or select the up arrow while recording to transcribe and send the whole draft with its attachments. An empty transcript sends nothing. If you type, change the attachments or change the chat settings while a send is being transcribed, Alloy keeps the updated draft for review. Alloy releases the microphone before transcription.

Use **Esc** or the **×** beside the microphone to discard a recording or cancel transcription. Switching drafts, opening a modal such as Settings or search, hiding the window or closing Alloy also cancels the recording. A single take can run for up to five minutes. It then stops and transcribes automatically.

Alloy uses the default Windows input device. If it cannot open, check **Settings → System → Sound → Input** and allow desktop microphone access under **Settings → Privacy & security → Microphone**.

## What stays on the device

The Windows app captures audio with CPAL and downmixes it to mono. It rejects silence and isolated clicks, then pipes an in-memory WAV to a bundled, CPU-only whisper.cpp process. The helper is controlled by a Windows Job Object and exits after each take. The app reads the transcript from stdout. No temporary recording file, account, network call, separate runtime or model download is needed for dictation. The inserted text follows the same draft-saving and sending rules as typed text.

## Included software

The installer places these files under `resources/dictation` next to the app.

| Component | Origin and license |
| --- | --- |
| `ggml-base.en-q8_0.bin` | [Whisper base.en](https://github.com/openai/whisper#license), quantized to Q8_0 by the [whisper.cpp model publisher](https://huggingface.co/ggerganov/whisper.cpp). Both the original weights and converted model use MIT. |
| `ggml-silero-v6.2.0.bin` | [Silero VAD](https://github.com/snakers4/silero-vad), MIT, converted by [ggml-org](https://huggingface.co/ggml-org/whisper-vad). It distinguishes speech from background noise before transcription. |
| `whisper-avx2.exe` and `whisper-x64.exe` | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) v1.9.6, MIT. Both are built from the same pinned source. The app selects the AVX2 build on supported CPUs and a baseline x64 build elsewhere. |
| Notices and checksums | `LICENSE-Whisper.txt`, `LICENSE-whisper.cpp.txt`, `LICENSE-Silero.txt`, `LICENSE-Apache-2.0.txt`, `NOTICE.txt`, `SHA256SUMS.txt`. The notices include the component attributions and the Apache 2.0 terms used for CPAL, dasp_sample and hound. |

The checked-in binaries use a static MSVC runtime. The build rejects additional DLL dependencies beyond the Windows system libraries KERNEL32 and ADVAPI32. The upstream [speech sample](https://github.com/ggml-org/whisper.cpp/blob/96ec4d9823e9d0211944172da35f9f29134af990/samples/jfk.wav) is used only in tests and stays outside the installer.

## Verification

Run these commands from the repository root on Windows with development dependencies installed.

```powershell
.\tools\build-dictation.ps1 -VerifyOnly
cargo test -p alloy dictation
node tools/test-dictation-ui.mjs
npm run test:windows
```

The first command checks both models, executables, fixture and notices locally. The Rust tests feed prerecorded speech through the same downmix, WAV encoding, process launch and transcription path as a real recording. They also check silence, background noise, cancellation and session isolation. The browser test uses a temporary headless Chrome profile with a simulated Tauri bridge. It tests recording controls, errors and late results after cancellation or a draft switch.

The Windows test uses the real Tauri bridge and the packaged speech engine. Its separate test build replaces the input device with prerecorded speech. The test starts recording, cancels through Settings, starts another take, stops and verifies the transcript appears in an existing editable draft without sending anything. A separate take verifies that the arrow sends the transcribed draft exactly once to a local test endpoint. These checks leave the physical microphone closed.

For a physical-device check, disconnect from the network and start with an unsent draft. Record a short sentence, stop, verify the microphone indicator disappears, and confirm the draft remains editable. Repeat and discard the second take. Confirm the original draft and attachments are intact.

## Rebuilding the packaged files

The normal app build uses the checked-in assets. To rebuild both helpers, use Visual Studio 2022 Build Tools with the C++ workload, Windows SDK and CMake integration, then run `.\tools\build-dictation.ps1`. The script downloads the pinned source archive and models into `target/dictation` if absent, checks their SHA-256 digests before use, and builds the command-line target from a fresh source tree. The installed dictation feature contains no updater or downloader.

Run the verification commands again before packaging. When changing the pinned versions, review the upstream licenses and update the accompanying notices.
