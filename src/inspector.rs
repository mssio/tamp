use crate::{app::*, bridge::*, queue::*};
use leptos::prelude::*;
use serde_json::json;
use tamp_shared::*;
#[component]
pub fn Inspector(ui: Ui) -> impl IntoView {
    let current = Memo::new(move |_| {
        ui.with(|m| {
            m.snapshot
                .jobs
                .iter()
                .find(|j| Some(j.id) == m.selected)
                .cloned()
        })
    });
    view! {<aside><h3>{move||ui.with(|m|if m.selection.len()>1{format!("{} selected",m.selection.len())}else{"Job details".into()})}</h3>
    <Show when=move||ui.with(|m|m.selection.len()>1)>
        <p>"Remove selected jobs from the queue. Active jobs stay in place and files stay on disk."</p>
        <button disabled=move||ui.with(|m|m.removable().is_empty()) on:click=move|_|remove_selected(ui)>
            {move||ui.with(|m|format!("Remove {} from queue",m.removable().len()))}
        </button>
    </Show>
    {move||current.get().map(|j|{
    let decode_failed=j.decode_failed();
    let id=j.id;let mode=j.mode;let(a,b)=mode.bounds();let editable=j.status.editable();
    let position=if mode==Mode::Vt{j.quality.0-a}else{b-j.quality.0};
    let display=RwSignal::new(j.quality.0);
    let file=move|action:&str|command(ui,"file_action",json!({"id":id,"action":action}));
    view!{
    <b>{j.source.file_name().unwrap_or_default().to_string_lossy().into_owned()}</b>
    <p>{j.source.display().to_string()}</p>
    <small>{format!("{} · {}-bit · {} fps",j.media.codec,j.media.depth,j.media.fps)}</small>
    <p>{status(&j)}</p>
    {(j.status==JobStatus::Completed).then(||view!{<p>{format!("{} → {}",size(j.input),size(j.output))}</p><button on:click=move|_|file("output")>"Reveal in Finder"</button>})}
    {(j.best_effort && !decode_failed).then(||view!{<p class="warning">"Best effort may skip frames or introduce visual glitches. Check playback before deleting the original."</p>})}
    {decode_failed.then(||view!{
        <div class="warning">
            <b>"Source video decoding error"</b>
            <p>{j.error.lines().next().unwrap_or_default().trim_start_matches(DECODE_ERROR).trim_start_matches(": ").to_owned()}</p>
            <p>"Retry keeps strict checks. Best effort may skip damaged frames or produce glitches."</p>
            <div class="actions">
                <button on:click=move|_|send(ui,Request::Retry(id))>"Retry"</button>
                <button on:click=move|_|send(ui,Request::RetryBestEffort(id))>"Retry ignoring decoding errors"</button>
            </div>
        </div>
    })}
    <hr/><h3>"Encoder"</h3>
    <select disabled=!editable prop:value=(mode as usize).to_string() on:change=move|ev|send(ui,Request::Change(id,mode_index(&event_target_value(&ev))))>{options()}</select>
    {(j.media.codec==if mode==Mode::Av1{"av1"}else{"hevc"}).then(||view!{<p>"ⓘ Already " {j.media.codec.to_uppercase()}</p>})}
    <div class="bar"><b>"Quality"</b><span class="space">{if mode==Mode::Vt{"Q "}else{"CRF "}}{move||display.get()}</span>
    <button disabled=!editable on:click=move|_|send(ui,Request::SetQuality(id,ui.get_untracked().snapshot.settings.quality[mode as usize]))>"Reset"</button></div>
    <input aria-label="Quality" type="range" disabled=!editable min=0 max=b-a prop:value=position.to_string()
    on:input=move|ev|display.set(mode.quality(event_target_value(&ev).parse().unwrap_or_default()).0)
    on:change=move|_|send(ui,Request::SetQuality(id,Quality(display.get_untracked())))/>
    <div class="ends"><small>"Smaller file"</small><small>"Higher quality"</small></div>
    <hr/><h3>"Output"</h3><p>{j.target.display().to_string()}</p>
    {j.reviewed.then(||view!{<p>"Source changed. Review this recording again."</p>})}
    {j.warnings.into_iter().map(|s|view!{<p class="warning">{s}</p>}).collect_view()}
    {(!j.error.is_empty()).then(||view!{<details><summary>{if decode_failed{"View technical details".to_string()}else{j.error.lines().next().unwrap_or_default().to_string()}}</summary><pre>{j.error}</pre><button on:click=move|_|file("error")>"Copy Error"</button></details>})}
    <div class="actions">
    {(j.status==JobStatus::NeedsAttention).then(||view!{<button class="primary" on:click=move|_|send(ui,Request::Approve(id))>"Accept and queue"</button>})}
    {(j.status==JobStatus::Running).then(||view!{<button on:click=move|_|send(ui,Request::Cancel(id))>"Cancel"</button>})}
    {(!decode_failed && matches!(j.status,JobStatus::Failed|JobStatus::Cancelled|JobStatus::Skipped)).then(||view!{<button on:click=move|_|send(ui,Request::Retry(id))>"Retry"</button>})}
    {(!j.status.active()).then(||view!{
    <select prop:value="" on:change=move|ev|send(ui,Request::Duplicate(id,mode_index(&event_target_value(&ev))))><option disabled value="">"Duplicate job as…"</option>{options()}</select>
    <button on:click=move|_|send(ui,Request::Remove(id))>"Remove"</button>})}
    </div>}
    })}
    </aside>}
}
