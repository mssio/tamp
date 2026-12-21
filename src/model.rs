#[test]
fn gap_recovers() {
    let mut m = Model::default();
    m.snapshot.revision = 7;
    let snap = Snapshot {
        revision: 9,
        jobs: vec![Job {
            id: 1,
            status: JobStatus::Completed,
            attempt: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(m.state(snap.clone(), false), Sync::Refetch);
    m.state(snap, true);
    assert_eq!(
        m.progress(Progress {
            id: 1,
            attempt: 1,
            seq: 2,
            ..Default::default()
        }),
        Sync::Ignore
    );
    assert_eq!(m.snapshot.revision, 9);
    assert_eq!(m.snapshot.jobs[0].status, JobStatus::Completed);
}
use tamp_shared::*;
#[derive(Default, Clone)]
pub struct Model {
    pub snapshot: Snapshot,
    pub error: String,
    pub selected: Option<JobId>,
    pub settings: bool,
    pub dragging: Option<JobId>,
    pub menu: Option<JobId>,
}
#[derive(PartialEq, Debug)]
pub enum Sync {
    Applied,
    Ignore,
    Refetch,
}
impl Model {
    pub fn state(&mut self, mut s: Snapshot, force: bool) -> Sync {
        if s.revision < self.snapshot.revision {
            return Sync::Ignore;
        }
        if !force && s.revision > self.snapshot.revision + 1 {
            return Sync::Refetch;
        }
        for j in &mut s.jobs {
            if let Some(old) = self.snapshot.jobs.iter().find(|o| {
                o.id == j.id
                    && j.attempt == o.attempt
                    && o.progress.seq > j.progress.seq
                    && j.status == JobStatus::Running
            }) {
                j.progress = old.progress.clone()
            }
        }
        self.snapshot = s;
        Sync::Applied
    }
    pub fn progress(&mut self, p: Progress) -> Sync {
        if let Some(j) = self.snapshot.jobs.iter_mut().find(|j| {
            j.id == p.id
                && j.attempt == p.attempt
                && j.status == JobStatus::Running
                && p.seq > j.progress.seq
        }) {
            j.progress = p;
            Sync::Applied
        } else {
            Sync::Ignore
        }
    }
}
