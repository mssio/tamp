#[test]
fn display_values() {
    assert_eq!(split_name("Banff 🎥 0042.MOV").1, "0042.MOV");
    assert_eq!(savings(700, 280), Some(60.0));
    assert_eq!(savings(100, 120), Some(-20.0));
    assert_eq!(savings(0, 10), None);
}
use crate::{app::*, bridge::*};
use leptos::{prelude::*, task::spawn_local};
use serde_json::json;
use tamp_shared::*;
pub fn split_name(s: &str) -> (&str, &str) {
    s.split_at(s.char_indices().rev().nth(7).map_or(0, |x| x.0))
}
pub fn savings(a: u64, b: u64) -> Option<f64> {
    (a > 0).then(|| 100. * (a as f64 - b as f64) / a as f64)
}
pub fn size(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1e9)
    } else {
        format!("{:.1} MB", n as f64 / 1e6)
    }
}
pub fn status(j: &Job) -> String {
    match j.status {
        JobStatus::Running => format!(
            "{} · {}",
            j.progress
                .fraction
                .map(|x| format!("{}%", (x * 100.) as u32))
                .unwrap_or("Encoding".into()),
            j.progress
                .eta_seconds
                .map(|x| format!("{}:{:02} left", x / 60, x % 60))
                .unwrap_or("Estimating".into())
        ),
        JobStatus::Failed if j.decode_failed() => "Decoding failed".into(),
        JobStatus::Completed if j.best_effort => "Completed with warnings".into(),
        JobStatus::Waiting if j.best_effort => "Waiting · Best effort".into(),
        JobStatus::Completed => savings(j.input, j.output)
            .map(|v| {
                if v < 0. {
                    format!("{:.1}% larger", -v)
                } else {
                    format!("{v:.1}% saved")
                }
            })
            .unwrap_or("Completed".into()),
        JobStatus::NeedsAttention => "Review".into(),
        JobStatus::Waiting if j.interrupted => "Interrupted".into(),
        x => format!("{x:?}"),
    }
}
#[component]
pub fn QueueView(ui: Ui) -> impl IntoView {
    view! {<main>
    <div class="bar"><strong>"Queue"</strong>
    <button disabled=move||ui.with(|m|m.snapshot.jobs.is_empty()) on:click=move|_|ui.update(|m|m.select_all())>"Select all"</button><span class="space"></span><small>"New files"</small>
    <select aria-label="Default mode" prop:value=move||ui.with(|m|(m.snapshot.settings.mode as usize).to_string()) on:change=move|ev|{let mut s=ui.get_untracked().snapshot.settings;s.mode=mode_index(&event_target_value(&ev));send(ui,Request::Save(s))}>{options()}</select></div>
    <div class="cols labels"><span>"Source"</span><span>"Encoder"</span><span>"Status"</span></div>
    <div class="rows">
    <Show when=move||ui.with(|m|m.snapshot.jobs.is_empty())><div class="empty"><b>"Drop videos or folders here"</b><p>"Choose an encoder for each video, then start the queue."</p></div></Show>
    <For each=move||ui.with(|m|m.snapshot.jobs.iter().map(|j|j.id).collect::<Vec<_>>()) key=|id|*id children=move|id|view!{<Row ui id/>}/>
    </div>
    {move||ui.with(|m|m.menu).map(|id|view!{<div class="menu">{[("Copy filename","name"),("Copy path","path"),("Reveal in Finder","source")].into_iter().map(|(name,a)|view!{<button on:click=move|_|{command(ui,"file_action",json!({"id":id,"action":a}));ui.update(|m|m.menu=None)}>{name}</button>}).collect_view()}<button on:click=move|_|ui.update(|m|m.menu=None)>"Close"</button></div>})}</main>}
}
#[component]
fn Row(ui: Ui, id: JobId) -> impl IntoView {
    let job = Memo::new(move |_| {
        ui.with(|m| {
            m.snapshot
                .jobs
                .iter()
                .find(|j| j.id == id)
                .cloned()
                .unwrap_or_default()
        })
    });
    let thumb = RwSignal::new(String::new());
    let cache = Memo::new(move |_| ui.with(|m| m.snapshot.cache));
    Effect::new(move |_| {
        if cache.get() == 0 {
            thumb.set(String::new());
            return;
        }
        if thumb.get_untracked().is_empty() {
            spawn_local(async move {
                if let Ok(data) = call("thumbnail", json!({"id":id})).await {
                    if let Ok(bytes) = serde_json::from_str::<Vec<u8>>(&data) {
                        use base64::Engine;
                        thumb.try_set(format!(
                            "data:image/jpeg;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(bytes)
                        ));
                    }
                }
            })
        }
    });
    let select = move |toggle, range| ui.update(|m| m.select(id, toggle, range));
    view! {<button class="cols row" class:selected=move||ui.with(|m|m.selection.contains(&id)) attr:aria-pressed=move||ui.with(|m|m.selection.contains(&id).to_string()) on:click=move|e|select(e.meta_key(),e.shift_key())
    on:contextmenu=move|e|{e.prevent_default();select(false,false);ui.update(|m|m.error.clear());ui.update(|m|m.menu=Some(id))}
    on:pointerup=move|_|{if let Some(from)=ui.get_untracked().dragging{if from!=id{send(ui,Request::Move(from,id))}}}
    on:keydown=move|e|{if e.alt_key()&&matches!(e.key().as_str(),"ArrowUp"|"ArrowDown"){e.prevent_default();let ids:Vec<_>=ui.get_untracked().snapshot.jobs.into_iter().filter(|j|j.status.editable()).map(|j|j.id).collect();if let Some(i)=ids.iter().position(|v|*v==id){if let Some(to)=ids.get(if e.key()=="ArrowUp"{i.saturating_sub(1)}else{i+1}){send(ui,Request::Move(id,*to))}}}}>
    <div class="source"><span class="grip" on:pointerdown=move|_|if job.get().status.editable(){ui.update(|m|m.dragging=Some(id))}>"⠿"</span>
    <div class="thumb" style:background-image=move||format!("url('{}')",thumb.get())></div>
    {move||{let j=job.get();let name=j.source.file_name().unwrap_or_default().to_string_lossy();let(a,b)=split_name(&name);let secs=j.media.duration as u64;
    view!{<div class="space"><div class="filename" on:mouseover=move|ev|{let el=event_target::<web_sys::HtmlElement>(&ev);if el.scroll_width()>el.client_width(){el.set_title(&el.parent_element().unwrap().text_content().unwrap_or_default())}}><span>{a.to_owned()}</span>{b.to_owned()}</div><small>{format!("{} · {}:{:02} · {}",j.media.resolution,secs/60,secs%60,size(j.input))}</small></div>}}}</div>
    {move||{let j=job.get();view!{<div>{j.mode.label()}<small>{format!("{} {}",if j.mode==Mode::Vt{"Q"}else{"CRF"},j.quality.0)}</small></div>
    <div class="status">{status(&j)}{(j.status==JobStatus::Running).then(||view!{<progress max="1" value=j.progress.fraction></progress>})}</div>}}}
    </button>}
}

#[test]
fn recovery_labels() {
    let mut j = Job {
        status: JobStatus::Failed,
        error: DECODE_ERROR.into(),
        ..Default::default()
    };
    assert_eq!(status(&j), "Decoding failed");
    j.status = JobStatus::Completed;
    j.best_effort = true;
    assert_eq!(status(&j), "Completed with warnings");
}
