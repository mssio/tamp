use crate::{app::*, bridge::*, queue::size};
use leptos::prelude::*;
use tamp_shared::*;
fn change(ui: Ui, f: impl FnOnce(&mut Settings)) {
    let mut s = ui.get_untracked().snapshot.settings;
    f(&mut s);
    send(ui, Request::Save(s))
}
#[component]
pub fn SettingsView(ui: Ui) -> impl IntoView {
    let settings = Memo::new(move |_| ui.with(|m| m.snapshot.settings.clone()));
    view! {<div class="settings">
    <section><h3>"General"</h3>
    <label>"Appearance"<select prop:value=move||settings.get().theme on:change=move|ev|change(ui,|s|s.theme=event_target_value(&ev))><option>"System"</option><option>"Light"</option><option>"Dark"</option></select></label>
    <label><input type="checkbox" prop:checked=move||settings.get().notify on:change=move|ev|change(ui,|s|s.notify=event_target_checked(&ev))/>"Notify me when the queue finishes"</label>
    <hr/><h3>"Power Management"</h3>
    <label><input type="checkbox" prop:checked=move||settings.get().prevent_idle_sleep on:change=move|ev|change(ui,|s|s.prevent_idle_sleep=event_target_checked(&ev))/>"Prevent Mac from sleeping while encoding"</label>
    <p>"The display can still turn off. Normal sleep settings resume after encoding."</p></section>
    <section><h3>"Encoding"</h3>
    <label>"Default encoder"<select prop:value=move||(settings.get().mode as usize).to_string() on:change=move|e|change(ui,|s|s.mode=mode_index(&event_target_value(&e)))>{options()}</select></label>
    {MODES.into_iter().map(|m|{let(a,b)=m.bounds();view!{<label>{format!("{} · {} ({a}–{b})",m.label(),if m==Mode::Vt{"Q"}else{"CRF"})}<input type="number" min=a max=b prop:value=move||settings.get().quality[m as usize].0.to_string() on:change={move|e|if let Ok(n)=event_target_value(&e).parse::<i16>(){change(ui,|s|s.quality[m as usize]=Quality(n.clamp(a,b)))}}/></label>}}).collect_view()}
    <button on:click=move|_|change(ui,|s|{s.mode=Mode::Av1;s.quality=Settings::default().quality})>"Reset encoding defaults"</button></section>
    <section><h3>"FFmpeg"</h3><pre>{move||ui.with(|m|m.snapshot.tools.clone())}</pre>
    <label>"ffmpeg"<input type="text" placeholder="Automatic" prop:value=move||settings.get().ffmpeg on:change=move|e|change(ui,|s|s.ffmpeg=event_target_value(&e))/></label>
    <label>"ffprobe"<input type="text" placeholder="Automatic" prop:value=move||settings.get().ffprobe on:change=move|e|change(ui,|s|s.ffprobe=event_target_value(&e))/></label>
    <button on:click=move|_|send(ui,Request::Validate)>"Validate tools"</button></section>
    <section><h3>"Storage"</h3><div class="bar">"Thumbnail cache · "{move||ui.with(|m|size(m.snapshot.cache))}<button on:click=move|_|send(ui,Request::Cache)>"Clear cache"</button></div></section>
    </div>}
}
