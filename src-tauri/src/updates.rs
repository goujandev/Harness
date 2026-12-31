//! Keep verified update bytes in the native process until the user accepts a restart.
use super::{Eng, Library, R, dictation::Dictation, has_work};
use std::time::Duration;
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Updates(Mutex<Option<(Update, Vec<u8>)>>);

fn approved_package(version: &str, url: &str) -> bool {
    let mut parts = version.split('.');
    let stable = (0..3).all(|_| parts.next().is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
        && parts.next().is_none();
    stable && url == format!(
        "https://github.com/goujandev/alloy/releases/download/v{version}/Alloy_{version}_x64-setup.exe"
    )
}

fn supported() -> R<()> {
    if cfg!(any(debug_assertions, feature = "desktop-tests")) || !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Updates are available in the Windows x64 release of Alloy.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn prepare_update(
    app: AppHandle, updates: State<'_, Updates>, progress: Channel<i32>,
) -> R<Option<String>> {
    supported()?;
    let mut pending = updates.0.try_lock().map_err(|_| "An update check is already in progress.")?;
    if let Some((update, _)) = pending.as_ref() {
        return Ok(Some(update.version.clone()));
    }
    let updater = app.updater_builder()
        .timeout(Duration::from_secs(20))
        .restart_after_install(true)
        .build().map_err(|_| "Alloy’s updater is not configured correctly.")?;
    let Some(mut update) = updater.check().await
        .map_err(|_| "Couldn’t check GitHub for updates. Check your connection and try again.")?
    else { return Ok(None) };
    if !approved_package(&update.version, update.download_url.as_str()) {
        return Err("The update has an unexpected download address or version. Nothing was installed.".into());
    }
    update.timeout = Some(Duration::from_secs(1800));
    let mut received = 0u64;
    let mut last = -1;
    let _ = progress.send(last);
    // download() verifies the signature and its signed version before returning any bytes.
    let bytes = update.download(|count, total| {
        received = received.saturating_add(count as u64);
        if let Some(total) = total.filter(|n| *n > 0) {
            let percent = (received.saturating_mul(100) / total).min(99) as i32;
            if percent != last {
                last = percent;
                let _ = progress.send(percent);
            }
        }
    }, || {}).await.map_err(|_| "Couldn’t download or verify the update. Nothing was installed. Try again.")?;
    let version = update.version.clone();
    *pending = Some((update, bytes));
    Ok(Some(version))
}

#[tauri::command]
pub async fn install_update(
    e: Eng<'_>, updates: State<'_, Updates>, dictation: State<'_, Dictation>,
    media: Library<'_>, version: String,
) -> R<()> {
    supported()?;
    let pending = updates.0.try_lock().map_err(|_| "An update is still in progress.")?;
    let (update, bytes) = pending.as_ref().filter(|(u, _)| u.version == version)
        .ok_or("Check for updates again before restarting.")?;
    if has_work(&e) || dictation.active() || media.active() {
        return Err("Finish active tasks, background processes and recordings before restarting Alloy.".into());
    }
    // On Windows the plugin starts NSIS with /UPDATE and /R, then exits Alloy.
    // A failed launch leaves the verified package available for another attempt.
    update.install(bytes.as_slice()).map_err(|_| "Couldn’t start the update installer. Please try again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_expected_stable_windows_installer() {
        let url = "https://github.com/goujandev/alloy/releases/download/v0.3.3/Alloy_0.3.3_x64-setup.exe";
        assert!(approved_package("0.3.3", url));
        assert!(!approved_package("0.3.4", url));
        assert!(!approved_package("0.3.3", &url.replace("https:", "http:")));
        assert!(!approved_package("0.3.3", &url.replace("github.com", "github.com.invalid")));
        assert!(!approved_package("0.3.3", &url.replace("goujandev/alloy", "goujandev/Other")));
        assert!(!approved_package("0.3.3", &url.replace("x64", "arm64")));
        assert!(!approved_package("0.3.3-beta", &url.replace("0.3.3", "0.3.3-beta")));
    }
}
