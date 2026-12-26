use super::*;
use search_core::{Preview, PreviewRequest};
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{
    UriSchemeContext, UriSchemeResponder,
    http::{Request, Response},
    ipc::IpcResponse,
};

#[tauri::command]
pub async fn load_preview(
    app: tauri::AppHandle,
    query: PreviewRequest,
) -> CommandResult<tauri::ipc::Response> {
    let engine = app.state::<Index>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let body = match engine.preview(query)? {
            Preview::Image(bytes) => bytes.into(),
            document => document.body().map_err(|_| "Invalid preview")?,
        };
        Ok(tauri::ipc::Response::new(body))
    })
    .await
    .map_err(|_| "Preview unavailable")?
}

#[tauri::command]
pub fn close_preview(index: tauri::State<'_, Index>, request: u64, clear: bool) {
    index.close_preview(request, clear)
}

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

// Some WebKit media pipelines cannot issue requests to custom protocols.
// A short clip can use one binary response, never a JSON array of samples.
#[tauri::command]
pub async fn read_clip(
    app: tauri::AppHandle,
    token: String,
) -> CommandResult<tauri::ipc::Response> {
    let engine = app.state::<Index>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if ACTIVE.fetch_add(1, Ordering::Relaxed) >= 4 {
            ACTIVE.fetch_sub(1, Ordering::Relaxed);
            return Err("Media busy".into());
        }
        let response = engine.media_chunk(&token, None, false);
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        let chunk = response?;
        if chunk.size != chunk.data.len() as u64 {
            return Err("Range playback required".into());
        }
        Ok(tauri::ipc::Response::new(chunk.data))
    })
    .await
    .map_err(|_| "Playback unavailable")?
}
type Reply = Response<Vec<u8>>;
fn error(status: u16) -> Reply {
    Response::builder()
        .status(status)
        .header("Cache-Control", "no-store")
        .body(vec![])
        .unwrap()
}

fn stream(index: &Index, req: Request<Vec<u8>>) -> Reply {
    let token = &req.uri().path()[1..];
    let head = req.method() == "HEAD";
    let range = match req.headers().get("Range") {
        Some(v) => match v.to_str() {
            Ok(s) if s.len() < 64 => Some(s),
            _ => return error(416),
        },
        None => None,
    };
    let chunk = match index.media_chunk(token, range, head) {
        Ok(c) => c,
        Err("range") => return error(416),
        Err(_) => return error(403),
    };
    let partial = range.is_some() || (!head && chunk.to + 1 < chunk.size);
    let mut builder = Response::builder()
        .header("Content-Type", chunk.mime)
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "default-src 'none'; sandbox");
    if partial {
        builder = builder.status(206).header(
            "Content-Range",
            format!("bytes {}-{}/{}", chunk.from, chunk.to, chunk.size),
        );
    }
    builder
        .header(
            "Content-Length",
            if partial {
                chunk.to - chunk.from + 1
            } else {
                chunk.size
            },
        )
        .body(chunk.data)
        .unwrap()
}

pub fn serve(
    ctx: UriSchemeContext<'_, tauri::Wry>,
    req: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let Some(index) = ctx.app_handle().try_state::<Index>() else {
        return responder.respond(error(403));
    };
    if ctx.webview_label() != "main"
        || !matches!(req.method().as_str(), "GET" | "HEAD")
        || !req.body().is_empty()
        || req.uri().query().is_some()
        || !req
            .uri()
            .path()
            .strip_prefix('/')
            .is_some_and(|t| t.len() == 32 && t.bytes().all(|v| v.is_ascii_hexdigit()))
    {
        return responder.respond(error(403));
    }
    if ACTIVE.fetch_add(1, Ordering::Relaxed) >= 4 {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        return responder.respond(error(429));
    }
    let index = index.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let response = stream(&index, req);
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
        responder.respond(response)
    });
}
