mod actor;
mod commands;
mod diagnostics;
mod discovery;
mod platform;
mod probe;
mod process;
mod publication;
mod queue;
mod recipe;
mod store;
mod thumbnails;
pub use actor::{Event, Service};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
pub use store::Store;
use tauri::{Emitter, Manager, RunEvent};
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static CLOSING: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
pub fn run() {
    let app = tauri::Builder::default()
        .menu(|handle| {
            use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
            let menu = Menu::default(handle)?;
            let items = menu.items()?;
            let app_menu = items
                .first()
                .and_then(|item| item.as_submenu())
                .expect("macOS application menu");
            app_menu.insert(
                &MenuItem::with_id(handle, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?,
                2,
            )?;
            app_menu.insert(&PredefinedMenuItem::separator(handle)?, 3)?;
            Ok(menu)
        })
        .on_menu_event(|handle, event| {
            if event.id().as_ref() == "settings" {
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::settings(handle).await {
                        eprintln!("Settings: {err}")
                    }
                });
            }
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            windows::restore(
                app.get_webview_window("main").unwrap(),
                dir.join("frame.json"),
            )?;
            let (tx, mut rx) = tokio::sync::mpsc::channel(64);
            let handle = app.handle().clone();
            let s = tauri::async_runtime::block_on(async { Service::spawn(Store(dir), tx) });
            platform::SERVICE.set(s.clone()).ok();
            app.manage(s);
            platform::observe();
            tauri::async_runtime::spawn(async move {
                let mut guard = platform::PowerGuard::default();
                let mut appearance = None;
                while let Some(event) = rx.recv().await {
                    match event {
                        Event::State(s) => {
                            let theme = match s.settings.theme.as_str() {
                                "Dark" => Some(tauri::Theme::Dark),
                                "Light" => Some(tauri::Theme::Light),
                                _ => None, // Follow macOS, including future appearance changes.
                            };
                            if appearance != Some(theme) {
                                handle.set_theme(theme);
                                appearance = Some(theme);
                            }
                            let n = s.jobs.iter().filter(|j| j.status.active()).count();
                            ACTIVE.store(n, SeqCst);
                            guard.reconcile(s.settings.prevent_idle_sleep, n);
                            let _ = handle.emit("tamp-state", s);
                        }
                        Event::Progress(p) => {
                            let _ = handle.emit("tamp-progress", p);
                        }
                        Event::Notify(t) => platform::notify(&t),
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::dispatch,
            commands::thumbnail,
            commands::pick,
            commands::file_action,
        ])
        .build(tauri::generate_context!())
        .expect("Start Tamp");
    app.run(|h, e| match e {
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" && !CLOSING.load(SeqCst) => {
            api.prevent_close();
            if let Some(w) = h.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        RunEvent::Reopen { .. } => {
            if let Some(w) = h.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        RunEvent::ExitRequested { api, .. } if !DONE.load(SeqCst) => {
            api.prevent_exit();
            if CLOSING.load(SeqCst) {
                return;
            }
            if platform::needs_prompt(ACTIVE.load(SeqCst), false) && !platform::confirm() {
                return;
            }
            CLOSING.store(true, SeqCst);
            let h = h.clone();
            tauri::async_runtime::spawn(async move {
                let _ = h.state::<Service>().shutdown().await;
                DONE.store(true, SeqCst);
                h.exit(0);
            });
        }
        _ => {}
    })
}
mod windows;
