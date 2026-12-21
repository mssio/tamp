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
    pub selection: std::collections::BTreeSet<JobId>,
    pub(crate) anchor: Option<JobId>,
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
    fn sync_single(&mut self) {
        self.selected = if self.selection.len() == 1 {
            self.selection.first().copied()
        } else {
            None
        };
    }
    pub fn select(&mut self, id: JobId, toggle: bool, range: bool) {
        self.menu = None;
        if range && let Some(anchor) = self.anchor {
            let position = |key| self.snapshot.jobs.iter().position(|j| j.id == key);
            if let (Some(a), Some(b)) = (position(anchor), position(id)) {
                if !toggle {
                    self.selection.clear();
                }
                self.selection
                    .extend(self.snapshot.jobs[a.min(b)..=a.max(b)].iter().map(|j| j.id));
                self.sync_single();
                return;
            }
        }
        if !toggle {
            self.selection.clear();
        }
        if !self.selection.insert(id) {
            self.selection.remove(&id);
        }
        self.anchor = Some(id);
        self.sync_single();
    }
    pub fn select_all(&mut self) {
        self.selection = self.snapshot.jobs.iter().map(|j| j.id).collect();
        self.anchor = self.snapshot.jobs.first().map(|j| j.id);
        self.sync_single();
    }
    pub fn removable(&self) -> Vec<JobId> {
        self.snapshot
            .jobs
            .iter()
            .filter(|j| self.selection.contains(&j.id) && !j.status.active())
            .map(|j| j.id)
            .collect()
    }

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
        let ids: std::collections::HashSet<_> = s.jobs.iter().map(|j| j.id).collect();
        self.selection.retain(|id| ids.contains(id));
        if self.anchor.is_some_and(|id| !ids.contains(&id)) {
            self.anchor = None;
        }
        self.sync_single();
        if self.menu.is_some_and(|id| !ids.contains(&id)) {
            self.menu = None;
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

#[test]
fn multi_select() {
    let mut m = Model::default();
    for id in [4, 1, 3, 2] {
        m.snapshot.jobs.push(Job {
            id,
            status: if id == 1 {
                JobStatus::Running
            } else {
                JobStatus::Waiting
            },
            ..Default::default()
        })
    }
    m.select(4, false, false);
    m.select(3, false, true);
    assert_eq!(m.removable(), vec![4, 3]);
    m.select(4, true, false);
    assert_eq!(m.removable(), vec![3]);
    m.select_all();
    assert_eq!(m.removable(), vec![4, 3, 2]);
    let mut s = m.snapshot.clone();
    s.jobs.truncate(1);
    m.state(s, true);
    assert_eq!(m.selected, Some(4));
    assert_eq!(m.selection.len(), 1);
}
