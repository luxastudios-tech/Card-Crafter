//! Extra windows beside the main one, so a card can stay open while the test
//! bench runs. All windows share the open project; the main window owns it.

use cardforge_core::error::{CoreError, CoreResult};
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

pub const MAIN: &str = "main";
const PREFIX: &str = "side-";
const MAX_SIDE: usize = 8;

/// Every window but the main one.
pub fn close_side<R: Runtime>(app: &AppHandle<R>) {
    for (label, w) in app.webview_windows() {
        if label.starts_with(PREFIX) {
            let _ = w.destroy();
        }
    }
}

/// Open a screen, given by its address in the UI, in a window of its own.
// Async: on Windows, making a window inside a synchronous command locks up.
#[tauri::command]
pub async fn open_window(app: AppHandle, path: String) -> CoreResult<()> {
    if !path.starts_with('/') || path.len() > 500 || path.chars().any(char::is_control) {
        return Err(CoreError::Validation(
            "that screen can not be opened".into(),
        ));
    }
    let open = app.webview_windows();
    let label = (1..=MAX_SIDE)
        .map(|n| format!("{PREFIX}{n}"))
        .find(|l| !open.contains_key(l))
        .ok_or_else(|| {
            CoreError::Validation(format!(
                "at most {MAX_SIDE} extra windows can be open; close one first"
            ))
        })?;
    WebviewWindowBuilder::new(
        &app,
        &label,
        WebviewUrl::App(format!("index.html#{path}").into()),
    )
    .title("Homebrew")
    .inner_size(1100.0, 800.0)
    .min_inner_size(640.0, 500.0)
    .disable_drag_drop_handler()
    .build()
    .map_err(|e| CoreError::Validation(format!("the window could not be opened: {e}")))?;
    Ok(())
}

/// Close the extra windows, as when another project is opened.
#[tauri::command]
pub async fn close_side_windows(app: AppHandle) {
    close_side(&app);
}
