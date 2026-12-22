use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tamp_lib::{Event, Service, Store};
use tamp_shared::*;
use tokio::sync::mpsc;
fn fixture(src: &Path, ten: bool) {
    let mut c = Command::new("/opt/homebrew/bin/ffmpeg");
    let meta = src.with_extension("txt");
    fs::write(
        &meta,
        ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1900\ntitle=Lake\n",
    )
    .unwrap();
    let sub = src.with_extension("srt");
    fs::write(&sub, "1\n00:00:00,100 --> 00:00:01,000\nTest\n").unwrap();
    c.stdin(Stdio::null())
        .args([
            "-n",
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=24",
            "-f",
            "lavfi",
            "-i",
            "sine",
            "-i",
        ])
        .arg(meta);
    if ten {
        c.arg("-i").arg(sub);
    }
    c.args([
        "-map_chapters",
        "2",
        "-map",
        "0:v",
        "-map",
        "1:a",
        "-map",
        "1:a",
        "-c:a",
        "aac",
        "-c:v",
        "libx264",
        "-t",
        "2",
        "-metadata",
        "title=Banff",
    ]);
    if ten {
        c.args([
            "-map",
            "3:s",
            "-c:s",
            "srt",
            "-pix_fmt",
            "yuv420p10le",
            "-color_trc",
            "smpte2084",
        ]);
    }
    assert!(c.arg(src).status().unwrap().success());
}
async fn until(s: &Service, p: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let start = Instant::now();
    loop {
        let state = s.send(None).await.unwrap();
        if p(&state) {
            return state;
        }
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "timeout {state:?}"
        );
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}
#[tokio::test]
#[ignore = "requires Apple Silicon, Homebrew FFmpeg and VideoToolbox"]
async fn real_media_contract() {
    for ten in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("Banff '$ 🎥.mkv");
        fixture(&src, ten);
        let original = fs::read(&src).unwrap();
        let (tx, mut rx) = mpsc::channel(128);
        let service = Service::spawn(Store(dir.path().join("data")), tx);
        let consume = tokio::spawn(async move {
            let mut n = 0;
            while let Some(e) = rx.recv().await {
                if matches!(e, Event::Notify(_)) {
                    n += 1
                }
            }
            n
        });
        service
            .send(Some(Request::Add(vec![src.clone()])))
            .await
            .unwrap();
        let s = until(&service, |s| {
            s.jobs
                .first()
                .is_some_and(|j| j.status != JobStatus::Inspecting)
        })
        .await;
        assert!(s.jobs[0].status.editable(), "{s:?}");
        for m in [Mode::X265, Mode::Vt] {
            service.send(Some(Request::Duplicate(1, m))).await.unwrap();
        }
        let s = until(&service, |s| {
            s.jobs.len() == 3 && s.jobs.iter().all(|j| j.status != JobStatus::Inspecting)
        })
        .await;
        for j in &s.jobs {
            if ten {
                if j.mode != Mode::Av1 {
                    assert!(j.warnings.iter().any(|w| w.contains("subtitle")));
                }
                assert_eq!(j.status, JobStatus::NeedsAttention)
            }
            if j.status == JobStatus::NeedsAttention {
                service.send(Some(Request::Approve(j.id))).await.unwrap();
            }
        }
        let start = Instant::now();
        service.send(Some(Request::Start)).await.unwrap();
        let s = until(&service, |s| s.run_state == RunState::Idle).await;
        assert!(!s.summary.contains("· -"));
        println!("parallel {:?} {}", start.elapsed(), s.summary);
        for j in &s.jobs {
            assert_eq!(j.status, JobStatus::Completed, "{:?} {}", j.mode, j.error);
            let o = Command::new("/opt/homebrew/bin/ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_streams",
                    "-show_chapters",
                    "-of",
                    "json",
                ])
                .arg(&j.target)
                .output()
                .unwrap();
            let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
            assert!(!v["chapters"].as_array().unwrap().is_empty());
            let streams = v["streams"].as_array().unwrap();
            assert_eq!(
                streams[0]["codec_name"],
                if j.mode == Mode::Av1 { "av1" } else { "hevc" }
            );
            assert_eq!(
                streams[0]["pix_fmt"],
                if ten || j.mode == Mode::Av1 {
                    "yuv420p10le"
                } else {
                    "yuv420p"
                }
            );
            assert_eq!(
                streams
                    .iter()
                    .filter(|s| s["codec_type"] == "audio")
                    .count(),
                2
            );
        }
        assert_eq!(fs::read(src).unwrap(), original);
        service.shutdown().await.unwrap();
        assert_eq!(consume.await.unwrap(), 1);
    }
    let d = tempfile::tempdir().unwrap();
    let input = d.path().join("damaged.mkv");
    fixture(&input, false);
    let mut bytes = fs::read(&input).unwrap();
    // Break one video packet without destroying the container or the audio.
    let probe = Command::new("/opt/homebrew/bin/ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_packets",
            "-show_entries",
            "packet=pos,size",
            "-of",
            "json",
        ])
        .arg(&input)
        .output()
        .unwrap();
    let packets: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let packet = &packets["packets"][16];
    let pos = packet["pos"].as_str().unwrap().parse::<usize>().unwrap();
    let size = packet["size"].as_str().unwrap().parse::<usize>().unwrap();
    bytes[pos + 12..pos + size - 8].fill(0xff);
    fs::write(&input, &bytes).unwrap();
    let bad = d.path().join("invalid.mp4");
    fs::write(&bad, b"invalid").unwrap();
    let kept = d.path().join("keep.mkv");
    fixture(&kept, false);
    let target = d.path().join("keep-av1.mkv");
    fs::write(&target, b"existing").unwrap();
    let (tx, mut rx) = mpsc::channel(128);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let svc = Service::spawn(Store(d.path().join("app")), tx);
    svc.send(Some(Request::Add(vec![input, bad, kept])))
        .await
        .unwrap();
    let s = until(&svc, |s| {
        s.jobs.len() == 3 && s.jobs.iter().all(|j| j.status != JobStatus::Inspecting)
    })
    .await;
    assert_eq!(s.jobs[0].status, JobStatus::Waiting);
    svc.send(Some(Request::Start)).await.unwrap();
    let s = until(&svc, |s| s.run_state == RunState::Idle).await;
    assert_eq!(
        s.jobs.iter().map(|j| j.status).collect::<Vec<_>>(),
        [JobStatus::Failed, JobStatus::Failed, JobStatus::Skipped]
    );
    assert!(!d.path().join("damaged-av1.mkv").exists());
    assert_eq!(fs::read(target).unwrap(), b"existing");
    assert!(
        !fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".tamp-"))
    );
    assert!(
        s.jobs[0].error.starts_with("Source video decoding error"),
        "{}",
        s.jobs[0].error
    );
    let id = s.jobs[0].id;
    assert!(
        svc.send(Some(Request::RetryBestEffort(s.jobs[1].id)))
            .await
            .is_err()
    );
    svc.send(Some(Request::RetryBestEffort(id))).await.unwrap();
    let s = until(&svc, |s| s.jobs[0].status != JobStatus::Inspecting).await;
    assert!(s.jobs[0].best_effort);
    assert_eq!(s.jobs[0].status, JobStatus::Waiting);
    svc.send(Some(Request::Start)).await.unwrap();
    let s = until(&svc, |s| s.run_state == RunState::Idle).await;
    assert_eq!(
        s.jobs[0].status,
        JobStatus::Completed,
        "{}",
        s.jobs[0].error
    );
    assert!(s.jobs[0].best_effort && s.summary.contains("1 with warnings"));
    assert!(s.jobs[0].warnings.iter().any(|w| w.contains("[error]")));
    assert!(d.path().join("damaged-av1.mkv").is_file());
    assert_eq!(fs::read(d.path().join("damaged.mkv")).unwrap(), bytes);
    svc.shutdown().await.unwrap();
}
