#[test]
fn frame_fits() {
    let desktop = Frame(0, 0, 1710, 1073);
    assert_eq!(fit(None, desktop).size(), (1100, 720));
    assert_eq!(fit(Some(Frame(0, 0, 400, 300)), desktop).size(), (860, 540));
    assert_eq!(
        fit(Some(Frame(3000, 0, 1100, 720)), Frame(0, 0, 800, 500)).size(),
        (800, 500)
    );
}
use std::{fs, path::PathBuf};
use tauri::{LogicalPosition, LogicalSize, WebviewWindow, WindowEvent};
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Frame(i32, i32, u32, u32);
impl Frame {
    fn size(self) -> (u32, u32) {
        (self.2, self.3)
    }
}
fn fit(saved: Option<Frame>, v: Frame) -> Frame {
    let mut s = saved.unwrap_or(Frame(0, 0, 1100, 720));
    s.2 = s.2.max(860).min(v.2);
    s.3 = s.3.max(540).min(v.3);
    let x = v.0 + (v.2 - s.2) as i32;
    let y = v.1 + (v.3 - s.3) as i32;
    if saved.is_none() || s.0 > x || s.1 > y || s.0 < v.0 || s.1 < v.1 {
        s.0 = v.0 + (x - v.0) / 2;
        s.1 = v.1 + (y - v.1) / 2
    }
    s
}
pub fn restore(w: WebviewWindow, path: PathBuf) -> tauri::Result<()> {
    let saved = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Frame>(&b).ok());
    if let Some(m) = w.current_monitor()? {
        let a = m.work_area();
        let f = m.scale_factor();
        let p = a.position.to_logical(f);
        let size = a.size.to_logical::<u32>(f);
        let visible = Frame(p.x, p.y, size.width, size.height.saturating_sub(32));
        let s = fit(saved, visible);
        let (width, height) = s.size();
        w.set_min_size(Some(LogicalSize::new(
            860.min(visible.2),
            540.min(visible.3),
        )))?;
        w.set_size(LogicalSize::new(width, height))?;
        w.set_position(LogicalPosition::new(s.0, s.1))?;
    }
    let win = w.clone();
    w.on_window_event(move |e| {
        if matches!(
            e,
            WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::CloseRequested { .. }
        ) {
            if let (Ok(f), Ok(p), Ok(s)) =
                (win.scale_factor(), win.outer_position(), win.inner_size())
            {
                let p = p.to_logical(f);
                let s = s.to_logical(f);
                if let Ok(bytes) = serde_json::to_vec(&Frame(p.x, p.y, s.width, s.height)) {
                    let _ = fs::write(&path, bytes);
                }
            }
        }
    });
    Ok(())
}
