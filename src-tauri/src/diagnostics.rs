#[test]
fn fatal_even_on_zero() {
    let mut d = Diagnostics::new(10., Progress::default());
    d.stdout("out_time_us=5000000", Duration::from_secs(5));
    let sample = d
        .stdout("progress=continue", Duration::from_secs(5))
        .unwrap();
    d.stderr("[error] Error while decoding stream #0:0");
    for _ in 0..101 {
        d.stderr("[warning] warning")
    }
    assert_eq!(sample.fraction, Some(0.5));
    assert_eq!(sample.eta_seconds, Some(5));
    d.on_wake();
    d.stdout("out_time_us=6000000", Duration::from_secs(3606));
    let first = d
        .stdout("progress=continue", Duration::from_secs(3606))
        .unwrap();
    assert_eq!(first.eta_seconds, None);
    assert_eq!(first.fraction, Some(0.6));
    d.stdout("out_time_us=7000000", Duration::from_secs(3607));
    assert_eq!(
        d.stdout("progress=continue", Duration::from_secs(3607))
            .unwrap()
            .eta_seconds,
        Some(3)
    );
    assert_eq!(d.tail.len(), 100);
    assert!(!d.success(0));
}
use std::{collections::VecDeque, time::Duration};
use tamp_shared::Progress;
pub struct Diagnostics {
    pub tail: VecDeque<String>,
    pub fatal: bool,
    pub best_effort: bool,
    pub decode_issue: Option<String>,
    other_error: bool,
    p: Progress,
    duration: f64,
    position: f64,
    last: Option<(f64, f64)>,
    speed: f64,
}
impl Diagnostics {
    pub fn new(duration: f64, p: Progress) -> Self {
        Self {
            tail: Default::default(),
            fatal: false,
            best_effort: false,
            decode_issue: None,
            other_error: false,
            p,
            duration,
            position: 0.,
            last: Some((0., 0.)),
            speed: 0.,
        }
    }
    pub fn on_wake(&mut self) {
        self.last = None;
        self.speed = 0.;
        self.p.eta_seconds = None
    }
    pub fn stderr(&mut self, line: &str) {
        if is_decoder_error(line) {
            self.decode_issue.get_or_insert_with(|| line.to_owned());
            self.fatal |= !self.best_effort;
        } else if ["[error]", "[fatal]", "[panic]"]
            .iter()
            .any(|s| line.contains(s))
        {
            self.other_error = true;
            self.fatal = true;
        }
        if self.tail.len() == 100 {
            self.tail.pop_front();
        }
        self.tail.push_back(line.into());
    }
    pub fn failure(&self, raw: &str) -> String {
        if let Some(line) = &self.decode_issue {
            if !self.other_error || !self.best_effort {
                return explain(line, raw);
            }
        }
        raw.to_owned()
    }
    pub fn success(&self, exit: i32) -> bool {
        !self.fatal && exit == 0
    }
    pub fn stdout(&mut self, line: &str, elapsed: Duration) -> Option<Progress> {
        if let Some(v) = line.strip_prefix("out_time_us=") {
            self.position = self.position.max(v.parse::<u64>().ok()? as f64 / 1e6);
        }
        if !line.starts_with("progress=") {
            return None;
        }
        let t = elapsed.as_secs_f64();
        if let Some((prev, at)) = self.last {
            if t > at && self.position > prev {
                let rate = (self.position - prev) / (t - at);
                self.speed = if self.speed == 0. {
                    rate
                } else {
                    0.7 * self.speed + 0.3 * rate
                };
            }
        }
        self.last = Some((self.position, t));
        self.p.seq += 1;
        if self.duration > 0. {
            self.p.fraction = Some((self.position / self.duration).min(0.999));
            if self.speed > 0. {
                self.p.eta_seconds =
                    Some(((self.duration - self.position) / self.speed).ceil() as u32)
            }
        }
        Some(self.p.clone())
    }
}

#[test]
fn recovery_only_tolerates_decoder_errors() {
    let mut d = Diagnostics::new(0., Default::default());
    d.best_effort = true;
    d.stderr("[hevc @ 0x123] [error] Could not find ref with POC 268");
    d.stderr("[hevc @ 0x123] [error] Error constructing the frame RPS.");
    assert!(d.success(0));
    assert!(!d.success(1));
    assert!(d.decode_issue.as_deref().unwrap().contains("POC 268"));
    d.stderr("[out#0/mov @ 0xabc] [error] No space left on device");
    assert!(!d.success(0));
}

#[test]
fn legacy_failure_keeps_details() {
    let old = "Process failed (signal: 9 (SIGKILL))\n[hevc @ 0x123] [error] Could not find ref with POC 268";
    let msg = describe_failure(old);
    assert!(msg.starts_with("Source video decoding error"));
    assert!(msg.contains("missing reference frame"));
    assert!(msg.contains(old));
    assert_eq!(
        describe_failure("Process failed (signal: 9 (SIGKILL))"),
        "Process failed (signal: 9 (SIGKILL))"
    );
}

fn is_decoder_error(line: &str) -> bool {
    if line.contains("[fatal]") || line.contains("[panic]") {
        return false;
    }
    if line.contains("Error while decoding stream") {
        return true;
    }
    if !line.contains("[error]") {
        return false;
    }
    let component = line
        .trim_start_matches('[')
        .split(" @")
        .next()
        .unwrap_or("");
    matches!(
        component,
        "hevc"
            | "h264"
            | "av1"
            | "libdav1d"
            | "vp9"
            | "vp8"
            | "mpeg4"
            | "mpeg2video"
            | "prores"
            | "mjpeg"
    ) || component.contains("/vdec:")
        || line.contains("Error submitting packet to decoder")
}
fn explain(line: &str, raw: &str) -> String {
    let reason = if line.contains("Could not find ref with POC") {
        "FFmpeg encountered a missing reference frame."
    } else {
        "FFmpeg could not decode part of this recording."
    };
    format!(
        "{}: {reason} The source may be damaged.\n{raw}",
        tamp_shared::DECODE_ERROR
    )
}
// Upgrade persisted failures from versions that only reported the child exit status.
pub fn describe_failure(raw: &str) -> String {
    if raw.starts_with("Process failed")
        && let Some(line) = raw.lines().find(|l| is_decoder_error(l))
    {
        return explain(line, raw);
    }
    raw.to_owned()
}
