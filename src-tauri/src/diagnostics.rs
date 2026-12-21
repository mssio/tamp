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
        self.fatal |= ["[error]", "[fatal]", "[panic]", "Error while decoding"]
            .iter()
            .any(|s| line.contains(s));
        if self.tail.len() == 100 {
            self.tail.pop_front();
        }
        self.tail.push_back(line.into());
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
