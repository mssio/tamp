#[test]
fn quality_contract() {
    let s = Settings::default();
    assert!(s.prevent_idle_sleep);
    let mut saved = serde_json::to_value(&s).unwrap();
    saved.as_object_mut().unwrap().remove("prevent_idle_sleep");
    assert!(
        serde_json::from_value::<Settings>(saved)
            .unwrap()
            .prevent_idle_sleep
    );
    let off = Settings {
        prevent_idle_sleep: false,
        ..s.clone()
    };
    assert!(
        !serde_json::from_slice::<Settings>(&serde_json::to_vec(&off).unwrap())
            .unwrap()
            .prevent_idle_sleep
    );
    assert_eq!(s.mode, Mode::Av1);
    assert_eq!(s.quality, [Quality(20), Quality(16), Quality(90)]);
    assert_eq!(Mode::Av1.quality(30), Quality(10));
    assert_eq!(Mode::X265.quality(0), Quality(32));
    assert_eq!(Mode::Vt.quality(50), Quality(100));
    assert_eq!(
        serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap(),
        s
    );
}
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Av1,
    X265,
    Vt,
}
pub const MODES: [Mode; 3] = [Mode::Av1, Mode::X265, Mode::Vt];
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Quality(pub i16);
impl Mode {
    pub fn bounds(self) -> (i16, i16) {
        [(10, 40), (10, 32), (50, 100)][self as usize]
    }
    pub fn quality(self, position: i16) -> Quality {
        let (a, b) = self.bounds();
        Quality(if self == Self::Vt {
            a + position.clamp(0, b - a)
        } else {
            b - position.clamp(0, b - a)
        })
    }
    pub fn label(self) -> &'static str {
        ["AV1 · CPU", "HEVC · CPU", "HEVC · Hardware"][self as usize]
    }
}
fn yes() -> bool {
    true
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    pub quality: [Quality; 3],
    pub theme: String,
    pub notify: bool,
    #[serde(default = "yes")]
    pub prevent_idle_sleep: bool,
    pub ffmpeg: String,
    pub ffprobe: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Av1,
            quality: [Quality(20), Quality(16), Quality(90)],
            theme: "System".into(),
            notify: true,
            prevent_idle_sleep: true,
            ffmpeg: String::new(),
            ffprobe: String::new(),
        }
    }
}
pub type JobId = u32;
pub type AttemptId = u32;
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum JobStatus {
    #[default]
    Inspecting,
    NeedsAttention,
    Waiting,
    Running,
    Cancelling,
    Publishing,
    Completed,
    Failed,
    Cancelled,
    Skipped,
}
impl JobStatus {
    pub fn active(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling | Self::Publishing)
    }
    pub fn editable(self) -> bool {
        matches!(self, Self::Waiting | Self::NeedsAttention)
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Job {
    #[serde(default)]
    pub best_effort: bool,
    pub media: Media,
    pub fp: Option<Fingerprint>,
    pub reviewed: bool,
    pub id: JobId,
    pub attempt: AttemptId,
    pub source: PathBuf,
    pub target: PathBuf,
    pub mode: Mode,
    pub quality: Quality,
    pub warnings: Vec<String>,
    pub acknowledged: bool,
    pub status: JobStatus,
    pub input: u64,
    pub output: u64,
    pub error: String,
    pub interrupted: bool,
    pub progress: Progress,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    pub id: JobId,
    pub attempt: AttemptId,
    pub seq: u32,
    pub fraction: Option<f64>,
    pub eta_seconds: Option<u32>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub run_state: RunState,
    pub next: u32,
    pub notice: String,
    pub tools: String,
    pub cache: u64,
    pub revision: u32,
    pub jobs: Vec<Job>,
    pub settings: Settings,
    pub summary: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub u64, pub u64, pub u64, pub i64, pub i64);
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Media {
    pub codec: String,
    pub depth: u8,
    pub hdr: bool,
    pub dolby: bool,
    pub duration: f64,
    pub resolution: String,
    pub fps: String,
    pub streams: Vec<Stream>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub kind: String,
    pub codec: String,
    pub language: String,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum RunState {
    #[default]
    Idle,
    Running,
    Paused,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Request {
    Add(Vec<PathBuf>),
    Start,
    Pause,
    Cancel(JobId),
    Remove(JobId),
    RemoveMany(Vec<JobId>),
    Retry(JobId),
    RetryBestEffort(JobId),
    Approve(JobId),
    Duplicate(JobId, Mode),
    Change(JobId, Mode),
    SetQuality(JobId, Quality),
    Move(JobId, JobId),
    Clear,
    Save(Settings),
    Cache,
    Validate,
}

pub const DECODE_ERROR: &str = "Source video decoding error";
impl Job {
    pub fn decode_failed(&self) -> bool {
        self.status == JobStatus::Failed && self.error.starts_with(DECODE_ERROR)
    }
}
