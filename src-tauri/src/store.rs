#[test]
fn restart_idle() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store(tmp.path().into());
    let mut state = Persisted::default();
    state.snapshot.jobs.push(Job {
        id: 1,
        status: Running,
        ..Default::default()
    });
    let mut out = crate::publication::reserve(&tmp.path().join("file.mov"), 1).unwrap();
    std::fs::write(&out.temp, b"ok").unwrap();
    out.ready = Some(fingerprint(&out.temp).unwrap());
    std::fs::rename(&out.temp, &out.dest).unwrap();
    state.snapshot.jobs.push(Job {
        id: 2,
        status: Publishing,
        ..Default::default()
    });
    state.outputs.insert(2, out);
    store.save(&state).unwrap();
    let mut state = store.load().unwrap();
    state.recover();
    assert!(state.snapshot.jobs[0].interrupted);
    assert_eq!(state.snapshot.jobs[0].status, Waiting);
    assert_eq!(state.snapshot.jobs[1].status, Completed);
    assert_eq!(state.snapshot.run_state, RunState::Idle);
}
use crate::{discovery::fingerprint, publication::Output};
use std::{collections::BTreeMap, fs, io, path::PathBuf};
use tamp_shared::{JobStatus::*, *};
pub struct Store(pub PathBuf);
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
pub struct Persisted {
    pub snapshot: Snapshot,
    pub outputs: BTreeMap<JobId, Output>,
}
impl Store {
    pub fn save(&self, state: &Persisted) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer(&mut file, &(1, state))?;
        file.as_file().sync_all()?;
        file.persist(self.0.join("queue.json"))?;
        Ok(())
    }
    pub fn load(&self) -> io::Result<Persisted> {
        let path = self.0.join("queue.json");
        if !path.try_exists()? {
            return Ok(Default::default());
        }
        let (version, state): (u32, Persisted) = serde_json::from_slice(&fs::read(path)?)?;
        if version != 1 {
            return Err(io::Error::other("Unknown queue format"));
        }
        Ok(state)
    }
}
impl Persisted {
    pub fn recover(&mut self) {
        self.snapshot.run_state = RunState::Idle;
        for j in &mut self.snapshot.jobs {
            if j.status == Failed && !j.best_effort {
                j.error = crate::diagnostics::describe_failure(&j.error);
            }
            if j.status.active() {
                j.status = Waiting;
                j.interrupted = true;
                j.progress = Progress::default();
            }
            if let Some(o) = self.outputs.get(&j.id) {
                if let Some(fp) = &o.ready {
                    if fingerprint(&o.dest).ok().as_ref() == Some(fp) {
                        j.status = Completed;
                        j.interrupted = false;
                        j.output = fp.2;
                    } else if o.dest.exists() || !o.temp.exists() {
                        j.status = NeedsAttention;
                        j.error = "Check uncertain publication".into()
                    }
                }
                match o.discard() {
                    Ok(()) => {
                        self.outputs.remove(&j.id);
                    }
                    Err(e) => {
                        j.status = Failed;
                        j.error = format!("Recover partial on next launch: {e}");
                    }
                }
            }
        }
    }
}
#[test]
fn cleanup_before_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = Persisted::default();
    let mut o = crate::publication::reserve(&dir.path().join("result.mov"), 1).unwrap();
    fs::write(&o.temp, b"ok").unwrap();
    o.ready = Some(fingerprint(&o.temp).unwrap());
    fs::rename(&o.temp, &o.dest).unwrap();
    o.discard().unwrap();
    state.outputs.insert(1, o);
    state.snapshot.jobs.push(Job {
        id: 1,
        status: Publishing,
        ..Default::default()
    });
    state.recover();
    assert_eq!(state.snapshot.jobs[0].status, Completed);
    assert!(state.outputs.is_empty());
}
