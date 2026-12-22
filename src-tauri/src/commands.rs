use crate::{actor::Service, platform};
use tamp_shared::*;
use tauri::{Manager, State};
#[tauri::command]
pub async fn snapshot(s: State<'_, Service>) -> Result<Snapshot, String> {
    s.send(None).await
}
#[tauri::command]
pub async fn dispatch(s: State<'_, Service>, request: Request) -> Result<Snapshot, String> {
    s.send(Some(request)).await
}
#[tauri::command]
pub async fn thumbnail(s: State<'_, Service>, id: JobId) -> Result<Vec<u8>, String> {
    let state = s.send(None).await?;
    let f = state
        .jobs
        .iter()
        .find(|j| j.id == id)
        .and_then(|j| j.fp.as_ref())
        .ok_or("No thumbnail")?;
    std::fs::read(s.cache.key(f)).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn file_action(
    app: tauri::AppHandle,
    s: State<'_, Service>,
    id: JobId,
    action: String,
) -> Result<(), String> {
    let state = s.send(None).await?;
    let j = state
        .jobs
        .iter()
        .find(|j| j.id == id)
        .ok_or("Missing job")?;
    let text = match action.as_str() {
        "error" => j.error.clone(),
        "name" => j
            .source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        "output" if j.status == JobStatus::Completed => j.target.display().to_string(),
        "path" | "source" => j.source.display().to_string(),
        _ => return Err("Invalid action".into()),
    };
    app.run_on_main_thread(move || {
        platform::file(&text, matches!(action.as_str(), "output" | "source"))
    })
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn pick() {
    platform::pick()
}
pub async fn settings(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("settings") {
        return w.set_focus().map_err(|e| e.to_string());
    }
    tauri::WebviewWindowBuilder::new(
        &app,
        "settings",
        tauri::WebviewUrl::App("index.html?settings".into()),
    )
    .title("Tamp Settings")
    .title_bar_style(tauri::TitleBarStyle::Transparent)
    .inner_size(560., 650.)
    .build()
    .map(|_| ())
    .map_err(|e| e.to_string())
}
