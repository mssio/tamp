#[tokio::test]
async fn cancel_reaps() {
    let tools = resolve(&Settings::default()).unwrap();
    assert_eq!(tools.ffmpeg, PathBuf::from("/opt/homebrew/bin/ffmpeg"));
    let (tx, rx) = watch::channel(false);
    let job = tokio::spawn(async move {
        run(
            &tools.ffmpeg,
            [
                "-n", "-nostdin", "-re", "-f", "lavfi", "-i", "testsrc", "-f", "null", "-",
            ]
            .into_iter()
            .map(Into::into)
            .collect(),
            rx,
            None,
            None,
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    tx.send(true).unwrap();
    assert_eq!(job.await.unwrap().unwrap_err(), "Cancelled");
}
use crate::{diagnostics::Diagnostics, probe::parse_probe};
use std::{
    ffi::OsString,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tamp_shared::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::{mpsc, watch},
};
#[derive(Clone)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub version: String,
    pub encoders: String,
}
fn locate(name: &str, custom: &str) -> Result<PathBuf, String> {
    let p = if custom.is_empty() {
        ["/opt/homebrew/bin", "/usr/local/bin"]
            .into_iter()
            .map(|d| Path::new(d).join(name))
            .find(|p| p.is_file())
            .ok_or(format!("Missing {name}"))?
    } else {
        PathBuf::from(custom)
    };
    if !p.is_absolute() || p.file_name() != Some(name.as_ref()) || !p.is_file() {
        return Err(format!("Invalid {name} path"));
    }
    Ok(p)
}
pub fn resolve(s: &Settings) -> Result<Tools, String> {
    let ffmpeg = locate("ffmpeg", &s.ffmpeg)?;
    let ffprobe = locate("ffprobe", &s.ffprobe)?;
    let check = |p: &Path, flag: &str| -> Result<String, String> {
        let mut cmd = std::process::Command::new(p);
        if p == ffmpeg {
            cmd.args(["-n", "-nostdin"]);
        }
        let o = cmd
            .args(["-hide_banner", flag])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("Cannot validate {}", p.display()));
        }
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let mut version = String::new();
    for (p, n) in [(&ffmpeg, "ffmpeg"), (&ffprobe, "ffprobe")] {
        let v = check(p, "-version")?;
        if !v.starts_with(n) {
            return Err(format!("Expected {n}"));
        }
        version.push_str(v.lines().next().unwrap_or_default());
        version.push('\n')
    }
    let encoders = check(&ffmpeg, "-encoders")?;
    Ok(Tools {
        ffmpeg,
        ffprobe,
        version,
        encoders,
    })
}
pub struct Monitor {
    pub progress: Progress,
    pub duration: f64,
    pub tx: mpsc::Sender<Progress>,
    pub wake: watch::Receiver<u64>,
}
pub async fn run(
    path: &Path,
    args: Vec<OsString>,
    mut stop: watch::Receiver<bool>,
    monitor: Option<Monitor>,
    lock: Option<&std::fs::File>,
) -> Result<Vec<u8>, String> {
    if *stop.borrow() {
        return Err("Cancelled".into());
    }
    let mut cmd = Command::new(path);
    if let Some(file) = lock {
        let fd = file.as_raw_fd();
        // Keep only this attempt's lock across exec so crash recovery can detect a live writer.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Tool unavailable: {e}"))?;
    let mut out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let monitored = monitor.is_some();
    let read = tokio::spawn(async move {
        if let Some(mut m) = monitor {
            let mut lines = BufReader::new(out).lines();
            let start = Instant::now();
            let mut d = Diagnostics::new(m.duration, m.progress);
            while let Some(l) = lines.next_line().await? {
                if m.wake.has_changed().unwrap_or(false) {
                    m.wake.borrow_and_update();
                    d.on_wake()
                }
                if let Some(p) = d.stdout(&l, start.elapsed()) {
                    let _ = m.tx.try_send(p);
                }
            }
            Ok::<_, std::io::Error>(vec![])
        } else {
            let mut bytes = vec![];
            out.read_to_end(&mut bytes).await?;
            Ok(bytes)
        }
    });
    let (fatal, mut signal) = mpsc::channel(1);
    let drain = tokio::spawn(async move {
        let mut d = Diagnostics::new(0., Default::default());
        let mut buf = BufReader::new(err).split(b'\n');
        while let Some(line) = buf.next_segment().await? {
            d.stderr(&String::from_utf8_lossy(&line));
            if monitored && d.fatal {
                let _ = fatal.try_send(());
            }
        }
        Ok::<_, std::io::Error>(d)
    });
    let mut cancelled = false;
    let status = tokio::select! {
    s=child.wait()=>s,
    _=stop.changed()=>{cancelled=true;let _=child.start_kill();child.wait().await},
    Some(())=signal.recv()=>{let _=child.start_kill();child.wait().await}
    };
    let (data, diagnostics) = tokio::join!(read, drain);
    let d = diagnostics
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let status = status.map_err(|e| e.to_string())?;
    if cancelled {
        return Err("Cancelled".into());
    }
    if !d.success(status.code().unwrap_or(-1)) {
        return Err(format!(
            "Process failed ({status})\n{}",
            d.tail.into_iter().collect::<Vec<_>>().join("\n")
        ));
    }
    data.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}
pub async fn inspect(t: &Tools, path: &Path, stop: watch::Receiver<bool>) -> Result<Media, String> {
    let mut args: Vec<OsString> = [
        "-v",
        "error",
        "-show_format",
        "-show_streams",
        "-show_chapters",
        "-of",
        "json",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    args.push(path.into());
    parse_probe(&run(&t.ffprobe, args, stop, None, None).await?)
}
