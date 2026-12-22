use crate::model::{Model, Sync};
use leptos::{prelude::*, task::spawn_local};
use serde_json::{Value, json};
use tamp_shared::*;
use wasm_bindgen::prelude::*;
#[wasm_bindgen(inline_js = r#"
export function isSettings(){return location.search.includes("settings")}
export async function invoke(name,args){return JSON.stringify(await window.__TAURI__.core.invoke(name,JSON.parse(args)))}
export async function connect(cb){
const api=window.__TAURI__, cleanup=[], pending=[];let ready=false;
function emit(k,p){if(ready)cb(k,JSON.stringify(p));else pending.push([k,p])}
for(const k of ['tamp-state','tamp-progress'])cleanup.push(await api.event.listen(k,e=>emit(k,e.payload)));
if(!isSettings())cleanup.push(await api.webview.getCurrentWebview().onDragDropEvent(e=>{if(e.payload.type==='drop')emit('drop',e.payload.paths)}));
window.addEventListener('focus',()=>emit('refresh',null));
if(!isSettings())window.addEventListener('keydown',e=>{
 if(e.target.closest('input,select,textarea,[contenteditable]'))return;
 if(e.metaKey && e.key.toLowerCase()==='a'){e.preventDefault();emit('all',null)}
 if(!e.repeat && ['Backspace','Delete'].includes(e.key)){e.preventDefault();emit('remove',null)}
});
window.addEventListener('pagehide',()=>cleanup.forEach(f=>f()),{once:true});
cb('snapshot',JSON.stringify(await api.core.invoke('snapshot')));ready=true;
for(const [k,p] of pending)emit(k,p);
}
"#)]
extern "C" {
    pub fn isSettings() -> bool;
    #[wasm_bindgen(catch)]
    async fn invoke(name: &str, args: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn connect(cb: &JsValue) -> Result<JsValue, JsValue>;
}
pub type Ui = RwSignal<Model>;
pub async fn call(name: &str, args: Value) -> Result<String, String> {
    invoke(name, &args.to_string())
        .await
        .map(|v| v.as_string().unwrap_or_default())
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))
}
pub fn command(ui: Ui, name: &'static str, args: Value) {
    spawn_local(async move {
        match call(name, args).await {
            Ok(s) if matches!(name, "snapshot" | "dispatch") => receive(ui, "snapshot", &s),
            Ok(_) => (),
            Err(e) => ui.update(|m| m.error = e),
        }
    })
}
pub fn send(ui: Ui, r: Request) {
    ui.update(|m| m.error.clear());
    command(ui, "dispatch", json!({"request":r}))
}
pub fn remove_selected(ui: Ui) {
    let ids = ui.with_untracked(|m| m.removable());
    if !ids.is_empty() {
        send(ui, Request::RemoveMany(ids))
    }
}
fn receive(ui: Ui, k: &str, s: &str) {
    match k {
        "all" => ui.update(|m| m.select_all()),
        "remove" => remove_selected(ui),
        "refresh" => command(ui, "snapshot", json!({})),
        "drop" => {
            if let Ok(paths) = serde_json::from_str(s) {
                send(ui, Request::Add(paths))
            }
        }
        "tamp-progress" => {
            if let Ok(p) = serde_json::from_str(s) {
                ui.update(|m| {
                    m.progress(p);
                })
            }
        }
        _ => match serde_json::from_str(s) {
            Ok(v) => {
                let mut refresh = false;
                ui.update(|m| refresh = m.state(v, k == "snapshot") == Sync::Refetch);
                if refresh {
                    command(ui, "snapshot", json!({}))
                }
            }
            Err(e) => ui.update(|m| m.error = e.to_string()),
        },
    }
}
pub fn init() -> Ui {
    let ui = RwSignal::new(Model {
        settings: isSettings(),
        ..Default::default()
    });
    spawn_local(async move {
        let cb =
            Closure::<dyn Fn(String, String)>::new(move |k: String, s: String| receive(ui, &k, &s));
        if let Err(e) = connect(cb.as_ref()).await {
            ui.update(|m| m.error = format!("{e:?}"))
        }
        cb.forget();
    });
    ui
}
