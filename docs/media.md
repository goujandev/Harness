# Images and recordings

## View images beside the conversation

Click a pasted image, an image in a reply or a project image link. The conversation and composer resize to make room. Drag the divider or focus it and use the arrow keys. Double-click or press Enter on the divider to reset the split. At high zoom or in a narrow window, the preview can use the full space. Esc returns to the previous view.

Use the mouse wheel or the zoom buttons for detail. Drag to pan. **Fit to panel** restores the whole picture. The backdrop switch helps when a transparent PNG has dark line work.

- **Project pictures.** Alloy shows the current file, its path and a shortcut to File Explorer. Links can use Markdown, inline code or a simple filename. Automatic previews stay inside the project, even when the agent has more permissions. Moving a file or undoing its creation can leave a link with no preview. The app renders SVGs to pixels locally with external resources disabled.
- **Pictures returned directly by a model.** Supported API responses, image tools and compatible ChatGPT connections can supply pictures directly in a reply. **Save image** writes a copy to a destination you choose. Its location stays visible for this session. The original raster file remains in the chat. Large images may use smaller tiles when sent back to the model.
- **Generation depends on the connection.** A model that writes an SVG can display it in chat without a separate image service. A ChatGPT subscription can also use its own image capability when the installed Codex client and account expose it. The selected connection handles the prompt and requested references. There is no automatic switch to a paid image API. Remote HTTPS outputs remain links, so opening a chat does not silently download remote images.

## Attach a recording

Use **+**, drop the file or select a project file with **@**. You can attach up to four local MP4, M4V, MOV, WebM or MKV clips per message. Each clip can be up to one hour and 16 GB. Playback and decoding depend on the codecs in the file.

Alloy reads the duration, samples up to twelve frames spread over the clip, skips identical neighbouring pictures and transcribes English speech on your PC. The attachment shows progress and the parts the selected model can use. Remove a clip to cancel preparation. Click it to play, inspect the samples or jump to speech using the transcript timestamps.

| Selected model | Content sent when you send the message |
| --- | --- |
| Supports images | Sampled pictures with timestamps, plus any speech transcript |
| Text only | Transcript only. A silent recording needs a model with vision. |

The filename and duration accompany the message. The full recording and the local playback reference stay on the PC. This is a sampled view, so a change that flashes on screen between frames may be missed. Send a screenshot or a shorter clip to show a precise moment. Your provider may charge for the extracted text and images.

Playback uses a local file reference. If the original is removed, changed or moved, the chat still has the samples and transcript. Attach the file again to restore playback. The original video is outside the database and backups. On Windows devices that cannot play a source format directly, Alloy can prepare a temporary H.264 playback copy. Closing the preview releases it.

## Maintainer notes

The installer contains offline speech resources and a minimal Windows x64 build of FFmpeg and FFprobe. Network support is disabled. Media tools run in separate Windows jobs. The exact upstream archive, build script, notices, license and checksums are under `src-tauri/resources/media`. See [FFmpeg downloads and signature verification](https://ffmpeg.org/download.html), [Windows build notes](https://ffmpeg.org/platform.html) and the [FFmpeg license page](https://ffmpeg.org/legal.html).

```powershell
.\tools\build-media.ps1 -VerifyOnly
cargo test --locked --offline -p alloy media::
npm run test:windows
```

The optional `tools/prepare-video-fixture.mjs` creates the small local playback test from the Alloy mark and the [existing speech fixture](dictation.md). The fixture stays outside the installer. To exercise your own files, set `ALLOY_TEST_RECORDINGS` to a semicolon-separated list of local paths with speech, then run `cargo test --locked --offline -p alloy media::tests::local_recordings -- --ignored --nocapture`. The test uses an in-memory database and prints only counts and duration.
