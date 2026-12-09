//! `cfasset://<asset-id>` — serves asset files of the open project to the
//! WebView. Only registered asset ids of the open project resolve; the UI
//! never receives raw filesystem access.

use crate::state::AppState;
use tauri::http::{Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext};

pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let id = request.uri().path().trim_start_matches('/').to_string();
    let id = if id.is_empty() {
        request.uri().host().unwrap_or_default().to_string()
    } else {
        id
    };
    let state = ctx.app_handle().state::<AppState>();
    let result = state.with_project(|p| {
        let (asset, path) = cardforge_core::assets::resolve(p, &id)?;
        let bytes = std::fs::read(&path).map_err(|e| cardforge_core::CoreError::io(&path, e))?;
        Ok((asset.mime, bytes))
    });
    match result {
        Ok((mime, bytes)) => Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff")
            .header("Content-Security-Policy", "script-src 'none'")
            .body(bytes)
            .unwrap(),
        Err(e) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Content-Type", "text/plain")
            .body(e.to_string().into_bytes())
            .unwrap(),
    }
}
