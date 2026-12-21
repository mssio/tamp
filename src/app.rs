use leptos::prelude::*;
#[component]
pub fn App() -> impl IntoView {
    let ui = crate::bridge::init();
    view! {<main>{move||ui.with(|m|format!("{} videos {}",m.snapshot.jobs.len(),m.error))}</main>}
}
