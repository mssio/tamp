#[test]
fn cache_scoped() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("original");
    std::fs::write(&source, b"hi").unwrap();
    let cache = Cache(d.path().join("thumbs"));
    std::fs::create_dir(&cache.0).unwrap();
    let fp = Fingerprint::default();
    let mut changed = fp.clone();
    changed.3 = 55;
    std::fs::write(cache.key(&fp), b"x").unwrap();
    assert_ne!(cache.key(&fp), cache.key(&changed));
    cache.clear().unwrap();
    assert_eq!(cache.bytes(), 0);
    assert!(source.exists());
}
use crate::process::{Tools, run};
use std::{fs, io, path::PathBuf};
use tamp_shared::*;
#[derive(Clone)]
pub struct Cache(pub PathBuf);
impl Cache {
    pub fn key(&self, f: &Fingerprint) -> PathBuf {
        self.0
            .join(format!("{}-{}-{}-{}-{}.jpg", f.0, f.1, f.2, f.3, f.4))
    }
    pub fn clear(&self) -> io::Result<()> {
        if self.0.is_dir() {
            for e in fs::read_dir(&self.0)? {
                let p = e?.path();
                if p.extension() == Some("jpg".as_ref()) {
                    fs::remove_file(p)?
                }
            }
        }
        Ok(())
    }
    pub fn bytes(&self) -> u64 {
        fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }
    pub async fn render(
        t: &Tools,
        j: &Job,
        stop: tokio::sync::watch::Receiver<bool>,
    ) -> Result<Vec<u8>, String> {
        let args = vec![
            "-n".into(),
            "-nostdin".into(),
            "-v".into(),
            "error".into(),
            "-ss".into(),
            (j.media.duration * 0.1).to_string().into(),
            "-i".into(),
            j.source.clone().into_os_string(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=160:-2".into(),
            "-f".into(),
            "image2pipe".into(),
            "-c:v".into(),
            "mjpeg".into(),
            "pipe:1".into(),
        ];
        run(&t.ffmpeg, args, stop, None, None)
            .await
            .map(|r| r.stdout)
    }
}
