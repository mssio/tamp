#[test]
fn exclusive_publish() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mov");
    let dest = d.path().join("a-vt.mov");
    std::fs::write(&src, b"source").unwrap();
    let fp = fingerprint(&src).unwrap();
    let out = reserve(&dest, 1).unwrap();
    std::fs::write(&out.temp, b"video").unwrap();
    std::fs::write(&dest, b"other").unwrap();
    assert_eq!(
        out.publish(&src, &fp).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read(&dest).unwrap(), b"other");
    std::fs::remove_file(&dest).unwrap();
    std::fs::write(&src, b"replacement recording").unwrap();
    assert!(out.publish(&src, &fp).is_err());
    assert!(!dest.exists());
    out.discard().unwrap();
}
use crate::discovery::fingerprint;
use std::{
    ffi::CString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use tamp_shared::*;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Output {
    pub dest: PathBuf,
    pub temp: PathBuf,
    pub ready: Option<Fingerprint>,
}
pub fn reserve(dest: &Path, attempt: AttemptId) -> io::Result<Output> {
    if dest.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let dir = tempfile::Builder::new()
        .prefix(&format!(".tamp-{attempt}-"))
        .tempdir_in(dest.parent().unwrap())?;
    File::create_new(dir.path().join("writer"))?;
    let temp = dir
        .keep()
        .join("partial")
        .with_extension(dest.extension().unwrap());
    Ok(Output {
        dest: dest.into(),
        temp,
        ready: None,
    })
}
impl Output {
    pub fn lock(&self) -> io::Result<File> {
        let dir = self.temp.parent().unwrap();
        if dir.parent() != self.dest.parent()
            || !dir
                .file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b".tamp-")
            || dir.is_symlink()
            || self.temp.file_stem() != Some("partial".as_ref())
        {
            return Err(io::Error::other("Invalid attempt directory"));
        }
        let f = File::open(dir.join("writer"))?;
        f.try_lock()?;
        Ok(f)
    }
    pub fn publish(&self, source: &Path, original: &Fingerprint) -> io::Result<()> {
        if fingerprint(source)? != *original {
            return Err(io::Error::other("Source changed"));
        }
        let from = CString::new(self.temp.as_os_str().as_encoded_bytes())?;
        let to = CString::new(self.dest.as_os_str().as_encoded_bytes())?;
        // Both C strings remain alive for the syscall. RENAME_EXCL never replaces a destination.
        if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    pub fn discard(&self) -> io::Result<()> {
        let dir = self
            .temp
            .parent()
            .ok_or_else(|| io::Error::other("Missing attempt path"))?;
        // A crash may follow either unlink but precede the next journal save.
        if !dir.try_exists()? || (!dir.join("writer").try_exists()? && !self.temp.try_exists()?) {
            return Ok(());
        }
        let _guard = self.lock()?;
        if self.temp.try_exists()? {
            fs::remove_file(&self.temp)?
        }
        fs::remove_file(dir.join("writer"))?;
        fs::remove_dir(dir)
    }
}
