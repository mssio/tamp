use crate::{bridge::*, inspector::Inspector, queue::QueueView};
use leptos::prelude::*;
use serde_json::json;
use tamp_shared::*;
#[component]
pub fn App() -> impl IntoView {
    let ui = init();
    let settings = ui.get_untracked().settings;
    let active = move || ui.with(|m| m.snapshot.run_state == RunState::Running);
    let width = RwSignal::new(300i32);
    let resize = RwSignal::new(false);
    view! {
    <div class="shell" attr:data-theme=move||ui.with(|m|m.snapshot.settings.theme.clone())
    on:pointermove=move|ev|if resize.get_untracked(){width.set((ev.client_x()*-1+window().inner_width().unwrap().as_f64().unwrap() as i32).clamp(260,420))}
    on:pointerup=move |_|{resize.set(false);ui.update(|m|m.dragging=None)}>
    {move||ui.with(|m|{let msg=if m.error.is_empty(){&m.snapshot.notice}else{&m.error};(!msg.is_empty()).then(||view!{<div class="banner">{msg.clone()}</div>})})}
    {if settings{view!{<crate::settings::SettingsView ui/>}.into_any()}else{view!{
    <header><strong>"Tamp"</strong><div class="space"></div>
    <button on:click=move|_|command(ui,"pick",json!({}))>"＋ Add files"</button>
    <button class="primary" on:click=move|_|send(ui,if active(){Request::Pause}else{Request::Start})>{move||if active(){"Ⅱ  Pause queue"}else if ui.with(|m|m.snapshot.run_state==RunState::Paused){"▶  Resume queue"}else{"▶  Start queue"}}</button>
    <button title="Settings (⌘,)" on:click=move|_|command(ui,"settings",json!({}))>"⚙︎"</button></header>
    <div class="workspace" style:grid-template-columns=move||format!("minmax(0,1fr) 5px min({}px, 39%)",width.get())>
    <QueueView ui/><div class="handle" on:pointerdown=move|_|resize.set(true)></div><Inspector ui/>
    </div>
    <footer>{move||ui.with(|m|{let s=&m.snapshot;let n=s.jobs.iter().filter(|j|j.status.active()).count();let w=s.jobs.iter().filter(|j|j.status==JobStatus::Waiting).count();format!("{n} active  ·  {w} waiting  ·  {} total",s.jobs.len())})}
    <span>{move||ui.with(|m|m.snapshot.summary.clone())}</span>
    <button on:click=move|_|send(ui,Request::Clear)>"Clear history"</button></footer>
    }.into_any()}}
    </div>}
}
pub fn mode_index(value: &str) -> Mode {
    MODES[value.parse::<usize>().unwrap_or_default().min(2)]
}
pub fn options() -> impl IntoView {
    MODES
        .into_iter()
        .map(|m| view! {<option value=m as usize>{m.label()}</option>})
        .collect_view()
}
