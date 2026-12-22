#[test]
fn overlapping_drop() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    for n in ["2.mov", "10.mov", ".hidden.mov", "2-vt.mov"] {
        std::fs::write(dir.join(n), "a").unwrap();
    }
    std::os::unix::fs::symlink(&dir, dir.join("cycle")).unwrap();
    let before = fingerprint(&dir.join("2.mov")).unwrap();
    std::fs::write(dir.join("2.mov"), "longer").unwrap();
    assert_eq!(
        discover(&[dir.clone(), dir.join("2.mov")]),
        vec![dir.join("2.mov"), dir.join("10.mov")]
    );
    assert_ne!(before, fingerprint(&dir.join("2.mov")).unwrap());
}
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tamp_shared::Fingerprint;
pub fn fingerprint(p: &Path) -> io::Result<Fingerprint> {
    let m = p.metadata()?;
    Ok(Fingerprint(
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
    ))
}
pub fn discover(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut todo: Vec<_> = inputs.iter().cloned().map(|p| (p, true)).collect();
    let mut found = vec![];
    while let Some((p, explicit)) = todo.pop() {
        if p.is_dir() {
            if !p.is_symlink() {
                if let Ok(entries) = fs::read_dir(&p) {
                    for e in entries.flatten() {
                        if !e.file_name().as_encoded_bytes().starts_with(b".") {
                            todo.push((e.path(), false))
                        }
                    }
                } else if explicit {
                    found.push(p)
                }
            }
            continue;
        }
        if !explicit {
            let stem = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if ["-av1", "-vt", "-x265"].iter().any(|s| stem.ends_with(s)) || !p.is_file() {
                continue;
            }
        }
        found.push(p.canonicalize().unwrap_or(p));
    }
    found.sort_by(|a, b| {
        natord::compare(
            &a.file_name().unwrap_or_default().to_string_lossy(),
            &b.file_name().unwrap_or_default().to_string_lossy(),
        )
        .then(a.cmp(b))
    });
    found.dedup();
    found
}
