#[test]
fn two_slots() {
    let mut q = Queue::default();
    for (i, m) in [Mode::Av1, Mode::X265, Mode::Vt, Mode::Vt]
        .into_iter()
        .enumerate()
    {
        q.state.jobs.push(Job {
            id: i as u32 + 1,
            status: Waiting,
            mode: m,
            ..Default::default()
        })
    }
    assert!(q.schedule().is_empty());
    q.apply(Request::Start).unwrap();
    assert_eq!(q.schedule(), vec![1, 3]);
    let old = q.state.jobs[0].attempt;
    q.apply(Request::Pause).unwrap();
    assert!(q.apply(Request::Remove(1)).is_err());
    q.apply(Request::Cancel(1)).unwrap();
    q.finish(1, old, Cancelled).unwrap();
    q.apply(Request::Retry(1)).unwrap();
    assert_eq!(q.state.jobs[0].status, Inspecting);
    q.state.jobs[0].status = Waiting; // simulate successful reinspection
    q.apply(Request::Start).unwrap();
    assert_eq!(q.schedule(), vec![1]);
    assert!(q.finish(1, old, Completed).is_err());
}
#[test]
fn edits() {
    let mut q = Queue::default();
    q.add("a.mov".into());
    q.state.settings.quality[0] = Quality(24);
    q.add("b.mov".into());
    assert_eq!(q.state.jobs[0].quality, Quality(20));
    assert_eq!(q.state.jobs[1].quality, Quality(24));
    q.state.jobs[0].status = Waiting;
    assert!(q.apply(Request::Duplicate(1, Mode::Av1)).is_err());
    assert!(q.apply(Request::Duplicate(1, Mode::X265)).is_ok());
}
use crate::recipe::{recipe, target};
use std::path::PathBuf;
use tamp_shared::{JobStatus::*, *};
#[derive(Default)]
pub struct Queue {
    pub state: Snapshot,
}
impl Queue {
    pub fn index(&self, id: JobId) -> Result<usize, String> {
        self.state
            .jobs
            .iter()
            .position(|j| j.id == id)
            .ok_or("Job no longer exists".into())
    }
    pub fn add(&mut self, p: PathBuf) {
        let s = &mut self.state;
        let m = s.settings.mode;
        if s.jobs.iter().any(|j| {
            j.source == p
                && j.mode == m
                && (j.status == Inspecting || j.fp == crate::discovery::fingerprint(&p).ok())
        }) {
            return;
        }
        s.next += 1;
        s.jobs.push(Job {
            id: s.next,
            target: target(&p, m),
            source: p,
            mode: m,
            quality: s.settings.quality[m as usize],
            ..Default::default()
        })
    }
    pub fn schedule(&mut self) -> Vec<JobId> {
        let mut ids = vec![];
        let s = &mut self.state;
        if s.run_state != RunState::Running {
            return ids;
        }
        for hw in [false, true] {
            if s.jobs
                .iter()
                .any(|j| j.status.active() && (j.mode == Mode::Vt) == hw)
            {
                continue;
            }
            if let Some(j) = s
                .jobs
                .iter_mut()
                .find(|j| j.status == Waiting && (j.mode == Mode::Vt) == hw)
            {
                j.attempt += 1;
                j.status = Running;
                j.progress = Progress {
                    id: j.id,
                    attempt: j.attempt,
                    ..Default::default()
                };
                j.interrupted = false;
                ids.push(j.id)
            }
        }
        ids
    }
    #[cfg(test)]
    pub fn finish(&mut self, id: JobId, a: AttemptId, status: JobStatus) -> Result<(), String> {
        let i = self.index(id)?;
        let j = &mut self.state.jobs[i];
        if j.attempt != a || !j.status.active() {
            return Err("Stale attempt".into());
        }
        j.status = status;
        Ok(())
    }
    pub fn classify(&mut self, i: usize) {
        let j = &self.state.jobs[i];
        let conflict = self.state.jobs.iter().enumerate().any(|(n, k)| {
            n != i && k.target == j.target && (k.status.active() || k.status.editable())
        });
        let j = &mut self.state.jobs[i];
        j.error.clear();
        if j.target.exists() || conflict {
            j.status = Skipped;
            j.error = "Destination exists or reserved".into();
            return;
        }
        match recipe(
            &j.source,
            &j.target,
            &j.media,
            j.mode,
            j.quality,
            j.best_effort,
        ) {
            Err(e) => {
                j.status = Failed;
                j.error = e
            }
            Ok(r) => {
                j.warnings = r.warnings;
                j.status = if !j.acknowledged && (!j.warnings.is_empty() || j.reviewed) {
                    NeedsAttention
                } else {
                    Waiting
                }
            }
        }
    }
    pub fn apply(&mut self, r: Request) -> Result<(), String> {
        use Request::*;
        let s = &mut self.state;
        match r {
            Start => {
                s.run_state = RunState::Running;
                s.notice.clear()
            }
            Pause => s.run_state = RunState::Paused,
            Save(v) => {
                for m in MODES {
                    let (a, b) = m.bounds();
                    if !(a..=b).contains(&v.quality[m as usize].0) {
                        return Err("Quality outside limits".into());
                    }
                }
                s.settings = v
            }
            RemoveMany(ids) => {
                let ids: std::collections::HashSet<_> = ids.into_iter().collect();
                s.jobs
                    .retain(|job| job.status.active() || !ids.contains(&job.id));
            }
            Clear => s
                .jobs
                .retain(|j| j.status.active() || j.status.editable() || j.status == Inspecting),
            Remove(id)
            | Cancel(id)
            | Approve(id)
            | Retry(id)
            | RetryBestEffort(id)
            | Move(id, _)
            | Duplicate(id, _)
            | Change(id, _)
            | SetQuality(id, _) => {
                let i = s
                    .jobs
                    .iter()
                    .position(|j| j.id == id)
                    .ok_or("Missing job")?;
                let j = s.jobs[i].clone();
                match r {
                    Cancel(_) if j.status == Running => s.jobs[i].status = Cancelling,
                    Remove(_) if !j.status.active() => {
                        s.jobs.remove(i);
                    }
                    Retry(_) | RetryBestEffort(_)
                        if matches!(j.status, Failed | Cancelled | Skipped) =>
                    {
                        let recovery = matches!(r, RetryBestEffort(_));
                        if recovery && !j.decode_failed() {
                            return Err("Only failed video decodes can use best effort".into());
                        }
                        s.jobs[i].best_effort = recovery;
                        s.jobs[i].status = Inspecting;
                        s.jobs[i].error.clear()
                    }
                    Approve(_) if j.status == NeedsAttention => {
                        s.jobs[i].acknowledged = true;
                        self.classify(i)
                    }
                    Move(_, to) if j.status.editable() => {
                        let n = s
                            .jobs
                            .iter()
                            .position(|j| j.id == to && j.status.editable())
                            .ok_or("Select a pending destination")?;
                        let x = s.jobs.remove(i);
                        s.jobs.insert(n, x);
                    }
                    SetQuality(_, q) if j.status.editable() => {
                        let (a, b) = j.mode.bounds();
                        if !(a..=b).contains(&q.0) {
                            return Err("Invalid quality".into());
                        }
                        s.jobs[i].quality = q
                    }
                    Change(_, m) | Duplicate(_, m)
                        if j.status.editable()
                            || matches!(r, Duplicate(..))
                                && !j.status.active()
                                && j.fp.is_some() =>
                    {
                        let output = target(&j.source, m);
                        if s.jobs.iter().any(|k| {
                            (k.source == j.source && k.mode == m && k.fp == j.fp)
                                || (k.target == output
                                    && (k.status.active() || k.status.editable()))
                        }) {
                            return Err("Duplicate job or output".into());
                        }
                        let mut new = Job {
                            mode: m,
                            best_effort: false,
                            quality: s.settings.quality[m as usize],
                            target: output,
                            acknowledged: false,
                            progress: Default::default(),
                            output: 0,
                            ..j
                        };
                        if matches!(r, Duplicate(..)) {
                            s.next += 1;
                            new.id = s.next;
                            new.attempt = 0;
                            new.status = Inspecting;
                            s.jobs.push(new)
                        } else {
                            s.jobs[i] = new;
                            self.classify(i)
                        }
                    }
                    _ => return Err("Job is no longer editable".into()),
                }
            }
            _ => return Err("Requires service".into()),
        }
        Ok(())
    }
}
#[test]
fn duplicate_while_probing() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mov");
    std::fs::write(&src, b"source").unwrap();
    let mut q = Queue::default();
    q.add(src.clone());
    q.add(src);
    assert_eq!(q.state.jobs.len(), 1);
}

#[test]
fn batch_remove() {
    let mut q = Queue::default();
    for (id, status) in [
        (1, Waiting),
        (2, Running),
        (3, Completed),
        (4, Cancelling),
        (5, Publishing),
    ] {
        q.state.jobs.push(Job {
            id,
            status,
            ..Default::default()
        });
    }
    q.apply(Request::RemoveMany(vec![1, 2, 3, 4, 5, 6]))
        .unwrap();
    assert_eq!(
        q.state.jobs.iter().map(|j| j.id).collect::<Vec<_>>(),
        [2, 4, 5]
    );
}

#[test]
fn recovery_is_scoped_to_failed_job() {
    let mut q = Queue::default();
    q.state.jobs.push(Job {
        id: 1,
        status: Failed,
        error: DECODE_ERROR.into(),
        ..Default::default()
    });
    q.apply(Request::RetryBestEffort(1)).unwrap();
    assert!(q.state.jobs[0].best_effort);
    q.state.jobs[0].status = Waiting;
    q.state.next = 1;
    q.state.jobs[0].source = "source.mov".into();
    q.apply(Request::Duplicate(1, Mode::Vt)).unwrap();
    assert!(!q.state.jobs[1].best_effort);
    q.state.jobs[0].status = Failed;
    q.apply(Request::Retry(1)).unwrap();
    assert!(!q.state.jobs[0].best_effort);
}
