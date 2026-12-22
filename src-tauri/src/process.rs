#[tokio::test]
async fn cancel_reaps() {
    let tools = resolve(&Settings::default()).await.unwrap();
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
async fn checked(p: &Path, args: Vec<OsString>, limit: Duration) -> Result<String, String> {
    let (stop, rx) = watch::channel(false);
    let task = run(p, args, rx, None, None);
    tokio::pin!(task);
    let bytes = tokio::select! {
        res=&mut task=>res?,
        _=tokio::time::sleep(limit)=>{
            stop.send_replace(true);
            let _=task.await;
            return Err(format!("Validation timed out for {}",p.display()));
        }
    };
    Ok(String::from_utf8_lossy(&bytes.stdout).into_owned())
}
async fn check(p: &Path, flag: &str) -> Result<String, String> {
    let mut args = vec![];
    if p.file_name() == Some("ffmpeg".as_ref()) {
        args.extend([OsString::from("-n"), OsString::from("-nostdin")]);
    }
    args.extend([OsString::from("-hide_banner"), OsString::from(flag)]);
    checked(p, args, Duration::from_secs(3)).await
}
pub async fn resolve(s: &Settings) -> Result<Tools, String> {
    let ffmpeg = locate("ffmpeg", &s.ffmpeg)?;
    let ffprobe = locate("ffprobe", &s.ffprobe)?;
    let mut version = String::new();
    for (p, n) in [(&ffmpeg, "ffmpeg"), (&ffprobe, "ffprobe")] {
        let v = check(p, "-version").await?;
        if !v.starts_with(n) {
            return Err(format!("Expected {n}"));
        }
        version.push_str(v.lines().next().unwrap_or_default());
        version.push('\n')
    }
    let encoders = check(&ffmpeg, "-encoders").await?;
    Ok(Tools {
        ffmpeg,
        ffprobe,
        version,
        encoders,
    })
}
#[derive(Debug)]
pub struct Report {
    pub stdout: Vec<u8>,
    pub warning: Option<String>,
}
pub struct Monitor {
    pub best_effort: bool,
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
) -> Result<Report, String> {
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
    let best_effort = monitor.as_ref().is_some_and(|m| m.best_effort);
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
        d.best_effort = best_effort;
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
    let mut d = diagnostics
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let status = status.map_err(|e| e.to_string())?;
    if cancelled {
        return Err("Cancelled".into());
    }
    if !d.success(status.code().unwrap_or(-1)) {
        let raw = format!(
            "Process failed ({status})\n{}",
            d.tail.make_contiguous().join("\n")
        );
        return Err(d.failure(&raw));
    }
    let stdout = data
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(Report {
        stdout,
        warning: d.decode_issue,
    })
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
    parse_probe(&run(&t.ffprobe, args, stop, None, None).await?.stdout)
}
#[tokio::test]
async fn validation_times_out() {
    let path = locate("ffmpeg", "").unwrap();
    let args = [
        "-n", "-nostdin", "-re", "-f", "lavfi", "-i", "testsrc", "-f", "null", "-",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    let error = checked(&path, args, Duration::from_millis(150))
        .await
        .unwrap_err();
    assert!(error.contains("timed out"));
}
