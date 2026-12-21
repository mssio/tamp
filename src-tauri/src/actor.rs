#[cfg(test)]
mod tests {
    use super::*;
    fn active() -> Queue {
        let mut q = Queue::default();
        q.state.run_state = RunState::Running;
        for id in 1..=2 {
            q.state.jobs.push(Job {
                id,
                status: Waiting,
                ..Default::default()
            });
        }
        q.schedule();
        q
    }
    #[test]
    fn failed_attempt_drains() {
        let mut q = active();
        failure(&mut q, 0, "[error] decoding".into());
        assert_eq!(q.schedule(), [2]);
        assert_eq!(q.state.jobs[0].status, Failed);
        assert_eq!(q.state.jobs[1].status, Running);
    }
    #[test]
    fn disk_full() {
        let mut q = active();
        failure(&mut q, 0, "No space left on device".into());
        assert!(q.schedule().is_empty());
        assert_eq!(q.state.run_state, RunState::Paused);
        assert_eq!(q.state.jobs[1].status, Waiting);
    }
}
use crate::{
    discovery::*, process::*, publication::*, queue::Queue, recipe::recipe, store::*,
    thumbnails::Cache,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::Arc,
};
use tamp_shared::{JobStatus::*, *};
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
type Reply = oneshot::Sender<Result<Snapshot, String>>;
pub enum Event {
    State(Snapshot),
    Progress(Progress),
    Notify(String),
}
fn validate(tx: mpsc::Sender<Msg>, settings: Settings, reply: Option<Reply>) {
    tokio::spawn(async move {
        let result = resolve(&settings).await;
        let _ = tx.send(Msg::Validated(settings, result, reply)).await;
    });
}
enum Msg {
    Validated(Settings, Result<Tools, String>, Option<Reply>),
    User(Option<Request>, Reply),
    Found(Vec<PathBuf>, Mode, Quality),
    Probed(JobId, Result<(Fingerprint, Media), String>),
    Done(JobId, AttemptId, Result<Option<String>, String>),
    Thumb(PathBuf, u32, Vec<u8>),
    Wake,
    Quit(Reply),
}
#[derive(Clone)]
pub struct Service {
    tx: mpsc::Sender<Msg>,
    pub cache: Cache,
}
impl Service {
    pub fn spawn(store: Store, events: mpsc::Sender<Event>) -> Self {
        let (tx, rx) = mpsc::channel(128);
        let cache = Cache(store.0.join("thumbnails"));
        let svc = Self {
            tx: tx.clone(),
            cache: cache.clone(),
        };
        tokio::spawn(engine(store, events, tx, rx, cache));
        svc
    }
    pub async fn send(&self, r: Option<Request>) -> Result<Snapshot, String> {
        let (a, b) = oneshot::channel();
        self.tx
            .send(Msg::User(r, a))
            .await
            .map_err(|_| "Service closed")?;
        b.await.map_err(|_| "Service closed")?
    }
    pub async fn shutdown(&self) -> Result<Snapshot, String> {
        let (a, b) = oneshot::channel();
        self.tx
            .send(Msg::Quit(a))
            .await
            .map_err(|_| "Service closed")?;
        b.await.map_err(|_| "Service closed")?
    }
    pub async fn wake(&self) {
        let _ = self.tx.send(Msg::Wake).await;
    }
}
fn failure(q: &mut Queue, i: usize, error: String) {
    if [
        "No space left",
        "Tool unavailable",
        "Missing ff",
        "Read-only file system",
        "Disk quota",
    ]
    .iter()
    .any(|s| error.contains(s))
    {
        q.state.run_state = RunState::Paused;
        q.state.notice = error.clone();
    }
    let j = &mut q.state.jobs[i];
    j.status = if j.status == Cancelling {
        Cancelled
    } else if error.contains("Source changed") {
        j.reviewed = true;
        j.best_effort = false;
        j.acknowledged = false;
        Inspecting
    } else {
        Failed
    };
    j.error = error;
}
async fn encode(
    t: Tools,
    j: Job,
    out: Output,
    stop: watch::Receiver<bool>,
    monitor: Monitor,
) -> Result<Option<String>, String> {
    let fp = j.fp.as_ref().ok_or("Missing inspection")?;
    if fingerprint(&j.source).as_ref().ok() != Some(fp) {
        return Err("Source changed".into());
    }
    let r = recipe(
        &j.source,
        &out.temp,
        &j.media,
        j.mode,
        j.quality,
        j.best_effort,
    )?;
    let lock = out.lock().map_err(|e| e.to_string())?;
    let report = run(&t.ffmpeg, r.args, stop.clone(), Some(monitor), Some(&lock)).await?;
    let m = inspect(&t, &out.temp, stop).await?;
    let expected = if j.mode == Mode::Av1 {
        ("av1", 10)
    } else {
        ("hevc", j.media.depth)
    };
    if (m.codec.as_str(), m.depth) != expected {
        return Err("Output codec or depth mismatch".into());
    }
    Ok(report.warning)
}
async fn engine(
    store: Store,
    events: mpsc::Sender<Event>,
    tx: mpsc::Sender<Msg>,
    mut rx: mpsc::Receiver<Msg>,
    cache: Cache,
) {
    let mut p = match store.load() {
        Ok(p) => p,
        Err(e) => {
            while let Some(msg) = rx.recv().await {
                match msg {
                    Msg::User(_, reply) => {
                        let _ = reply.send(Err(format!("Preserving unreadable queue: {e}")));
                    }
                    Msg::Quit(a) => {
                        let _ = a.send(Ok(Snapshot::default()));
                        return;
                    }
                    _ => {}
                }
            }
            return;
        }
    };
    p.recover();
    let mut q = Queue { state: p.snapshot };
    let mut outputs = p.outputs;
    let mut tools = Err("Checking FFmpeg and FFprobe…".to_owned());
    let mut validating = true;
    validate(tx.clone(), q.state.settings.clone(), None);
    let mut controls = HashMap::<JobId, watch::Sender<bool>>::new();
    let mut probing = HashSet::new();
    let mut rendered = HashSet::new();
    let mut importing = 0usize;
    let (halt, _) = watch::channel(false);
    let (wake, _) = watch::channel(0u64);
    let (ptx, mut prx) = mpsc::channel::<Progress>(64);
    let probes = Arc::new(Semaphore::new(2));
    let thumbs = Arc::new(Semaphore::new(1));
    let mut gen_id = 0;
    let mut images = 0usize;
    let mut quit = None;
    let mut stats = (0, 0, 0i128, 0u32);
    let mut init = true;
    loop {
        let mut reply = None;
        let mut result = Ok(());
        if !init {
            let msg = tokio::select! {Some(m)=rx.recv()=>m,Some(update)=prx.recv()=>{
            if let Ok(i)=q.index(update.id){let j=&mut q.state.jobs[i];if j.attempt==update.attempt&&j.status==Running&&update.seq>j.progress.seq{
            j.progress=update.clone();let _=events.try_send(Event::Progress(update));}}continue
            }};
            match msg {
                Msg::Validated(settings, checked, response) => {
                    validating = false;
                    if response.is_none() {
                        tools = checked;
                    } else {
                        reply = response;
                        match checked {
                            Ok(t) => {
                                let mut merged = q.state.settings.clone();
                                merged.ffmpeg = settings.ffmpeg;
                                merged.ffprobe = settings.ffprobe;
                                result = q.apply(Request::Save(merged));
                                if result.is_ok() {
                                    tools = Ok(t);
                                }
                            }
                            Err(e) => result = Err(e),
                        }
                    }
                }
                Msg::User(None, a) => {
                    let _ = a.send(Ok(q.state.clone()));
                    continue;
                }
                Msg::User(Some(r), a) => {
                    if quit.is_some() {
                        let _ = a.send(Err("Closing".into()));
                        continue;
                    }
                    reply = Some(a);
                    match r {
                        Request::Add(inputs) => {
                            importing += 1;
                            let t = tx.clone();
                            let m = q.state.settings.mode;
                            let quality = q.state.settings.quality[m as usize];
                            tokio::task::spawn_blocking(move || {
                                let _ = t.blocking_send(Msg::Found(discover(&inputs), m, quality));
                            });
                        }
                        Request::Cache => {
                            gen_id += 1;
                            result = cache.clear().map_err(|e| e.to_string())
                        }
                        Request::Validate => {
                            if validating {
                                result = Err("Validation already running".into())
                            } else {
                                validating = true;
                                validate(tx.clone(), q.state.settings.clone(), reply.take());
                                continue;
                            }
                        }
                        Request::Save(ref s)
                            if s.ffmpeg != q.state.settings.ffmpeg
                                || s.ffprobe != q.state.settings.ffprobe =>
                        {
                            if validating {
                                result = Err("Validation already running".into())
                            } else {
                                validating = true;
                                validate(tx.clone(), s.clone(), reply.take());
                                continue;
                            }
                        }
                        Request::Retry(id) | Request::RetryBestEffort(id)
                            if outputs.contains_key(&id) =>
                        {
                            result = Err("Unresolved partial. Reopen Tamp to recover.".into())
                        }
                        _ => {
                            if matches!(r, Request::Start) && q.state.run_state == RunState::Idle {
                                stats = (0, 0, 0, 0)
                            }
                            result = q.apply(r);
                        }
                    }
                }
                Msg::Found(paths, m, quality) => {
                    importing -= 1;
                    if quit.is_none() {
                        let saved = q.state.settings.clone();
                        q.state.settings.mode = m;
                        q.state.settings.quality[m as usize] = quality;
                        for path in paths {
                            q.add(path)
                        }
                        q.state.settings = saved;
                    }
                }
                Msg::Probed(id, res) => {
                    probing.remove(&id);
                    if let Ok(i) = q.index(id) {
                        if quit.is_none() {
                            match res {
                                Ok((fp, media)) => {
                                    let j = &mut q.state.jobs[i];
                                    if j.fp.as_ref().is_some_and(|f| *f != fp) {
                                        j.acknowledged = false;
                                        j.reviewed = true;
                                        j.best_effort = false;
                                    }
                                    j.input = fp.2;
                                    j.fp = Some(fp);
                                    j.media = media;
                                    q.classify(i);
                                }
                                Err(e) if e == "No video stream" => {
                                    q.state.jobs.remove(i);
                                }
                                Err(e) => failure(&mut q, i, e),
                            }
                        }
                    }
                }
                Msg::Thumb(path, g, bytes) => {
                    images -= 1;
                    if g == gen_id && !bytes.is_empty() {
                        let _ = fs::create_dir_all(&cache.0);
                        let _ = fs::write(path, bytes);
                    }
                }
                Msg::Done(id, a, outcome) => {
                    let Ok(i) = q.index(id) else { continue };
                    let j = &mut q.state.jobs[i];
                    if j.attempt != a || !j.status.active() {
                        continue;
                    }
                    controls.remove(&id);
                    let mut res = outcome.map(|warning| {
                        if let Some(line) = warning {
                            j.warnings.push(line)
                        }
                    });
                    if quit.is_some() {
                        j.status = Waiting;
                        j.interrupted = true;
                    } else {
                        if j.status == Cancelling {
                            res = Err("Cancelled".into())
                        }
                        if res.is_ok() {
                            j.status = Publishing;
                            res = (|| {
                                let o = outputs.get_mut(&id).unwrap();
                                o.ready = Some(fingerprint(&o.temp).map_err(|e| e.to_string())?);
                                let out = o.clone();
                                store
                                    .save(&Persisted {
                                        snapshot: q.state.clone(),
                                        outputs: outputs.clone(),
                                    })
                                    .map_err(|e| {
                                        format!("Tool unavailable: saving publication: {e}")
                                    })?;
                                let j = &q.state.jobs[i];
                                out.publish(&j.source, j.fp.as_ref().unwrap())
                                    .map_err(|e| e.to_string())
                            })();
                        }
                        match res {
                            Ok(()) => {
                                let j = &mut q.state.jobs[i];
                                j.status = Completed;
                                j.output = outputs[&id].ready.as_ref().unwrap().2;
                                stats.0 += 1;
                                if j.best_effort {
                                    stats.3 += 1;
                                }
                                stats.2 += j.input as i128 - j.output as i128;
                            }
                            Err(e) => {
                                failure(&mut q, i, e);
                                if q.state.jobs[i].status == Failed {
                                    stats.1 += 1
                                }
                            }
                        }
                    }
                    if let Some(o) = outputs.remove(&id) {
                        if let Err(e) = o.discard() {
                            q.state.notice = format!("Partial cleanup: {e}");
                            outputs.insert(id, o);
                        }
                    }
                }
                Msg::Wake => {
                    wake.send_modify(|v| *v += 1);
                    for j in &mut q.state.jobs {
                        j.progress.eta_seconds = None
                    }
                }
                Msg::Quit(a) => {
                    quit = Some(a);
                    q.state.run_state = RunState::Idle;
                    halt.send_replace(true);
                    for c in controls.values() {
                        c.send_replace(true);
                    }
                }
            }
        }
        init = false;
        q.state.tools = match &tools {
            Ok(t) => format!(
                "{}\n{}\n{}",
                t.ffmpeg.display(),
                t.ffprobe.display(),
                t.version
            ),
            Err(e) => e.clone(),
        };
        q.state.cache = cache.bytes();
        if quit.is_none() {
            for j in &mut q.state.jobs {
                if j.status == Cancelling {
                    if let Some(c) = controls.get(&j.id) {
                        c.send_replace(true);
                    }
                }
                if !validating && j.status == Inspecting && probing.insert(j.id) {
                    let id = j.id;
                    let path = j.source.clone();
                    let tools = tools.clone();
                    let t = tx.clone();
                    let sem = probes.clone();
                    let stop = halt.subscribe();
                    tokio::spawn(async move {
                        let res = async {
                            let _permit = sem.acquire().await.unwrap();
                            let tools = tools?;
                            let f = fingerprint(&path).map_err(|e| e.to_string())?;
                            let media = inspect(&tools, &path, stop).await?;
                            Ok((f, media))
                        }
                        .await;
                        let _ = t.send(Msg::Probed(id, res)).await;
                    });
                }
                if let (Some(fp), Ok(tools)) = (&j.fp, &tools) {
                    let path = cache.key(fp);
                    if rendered.insert(path.clone()) && !path.exists() {
                        images += 1;
                        let sem = thumbs.clone();
                        let t = tx.clone();
                        let tools = tools.clone();
                        let job = j.clone();
                        let stop = halt.subscribe();
                        let g = gen_id;
                        tokio::spawn(async move {
                            let _permit = sem.acquire().await.unwrap();
                            let bytes = Cache::render(&tools, &job, stop).await.unwrap_or_default();
                            let _ = t.send(Msg::Thumb(path, g, bytes)).await;
                        });
                    }
                }
            }
        }
        let mut pending = vec![];
        while !validating {
            let ids = q.schedule();
            if ids.is_empty() {
                break;
            }
            for id in ids {
                let i = q.index(id).unwrap();
                let j = &q.state.jobs[i];
                let enc = ["libsvtav1", "libx265", "hevc_videotoolbox"][j.mode as usize];
                match &tools {
                    Err(e) => {
                        let e = e.clone();
                        q.state.run_state = RunState::Paused;
                        q.state.notice = e;
                        q.state.jobs[i].status = Waiting
                    }
                    Ok(t) if !t.encoders.contains(enc) => {
                        failure(&mut q, i, format!("Encoder unavailable: {enc}"));
                        stats.1 += 1;
                    }
                    Ok(t) => match reserve(&j.target, j.attempt) {
                        Ok(out) => {
                            outputs.insert(id, out.clone());
                            pending.push((j.clone(), out, t.clone()));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            q.state.jobs[i].status = Skipped;
                            q.state.jobs[i].error = "Destination exists".into()
                        }
                        Err(e) => {
                            failure(&mut q, i, e.to_string());
                            stats.1 += 1
                        }
                    },
                }
            }
        }
        if q.state.run_state == RunState::Running
            && importing == 0
            && probing.is_empty()
            && !q
                .state
                .jobs
                .iter()
                .any(|j| j.status.active() || matches!(j.status, Inspecting | Waiting))
        {
            q.state.run_state = RunState::Idle;
            let blocked = q
                .state
                .jobs
                .iter()
                .filter(|j| j.status == NeedsAttention)
                .count();
            q.state.summary = format!(
                "{} completed · {} failed · {} need review · {:.1} MB {}",
                stats.0,
                stats.1,
                blocked,
                stats.2.abs() as f64 / 1e6,
                if stats.2 < 0 { "larger" } else { "saved" }
            );
            if stats.3 > 0 {
                q.state
                    .summary
                    .push_str(&format!(" · {} with warnings", stats.3));
            }
            if q.state.settings.notify {
                let _ = events.send(Event::Notify(q.state.summary.clone())).await;
            }
        }
        q.state.revision += 1;
        let state = Persisted {
            snapshot: q.state.clone(),
            outputs: outputs.clone(),
        };
        if let Err(e) = store.save(&state) {
            q.state.run_state = RunState::Paused;
            q.state.notice = format!("Could not save queue: {e}");
            result = Err(q.state.notice.clone());
            for (j, o, _) in pending.drain(..) {
                let _ = o.discard();
                outputs.remove(&j.id);
                let i = q.index(j.id).unwrap();
                q.state.jobs[i].status = Waiting;
            }
        }
        for (j, out, t) in pending {
            let (s, r) = watch::channel(false);
            controls.insert(j.id, s);
            let tx = tx.clone();
            let id = j.id;
            let a = j.attempt;
            let monitor = Monitor {
                best_effort: j.best_effort,
                progress: j.progress.clone(),
                duration: j.media.duration,
                tx: ptx.clone(),
                wake: wake.subscribe(),
            };
            tokio::spawn(async move {
                let res = encode(t, j, out, r, monitor).await;
                let _ = tx.send(Msg::Done(id, a, res)).await;
            });
        }
        let _ = events.send(Event::State(q.state.clone())).await;
        if let Some(a) = reply {
            let _ = a.send(result.clone().map(|_| q.state.clone()));
        }
        if !validating && controls.is_empty() && probing.is_empty() && images == 0 && importing == 0
        {
            if let Some(a) = quit.take() {
                let _ = a.send(result.map(|_| q.state));
                return;
            }
        }
    }
}
