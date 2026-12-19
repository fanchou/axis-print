//! Write next to the destination so a short write cannot truncate a prior save.
use std::{
    fs::{self, File},
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

pub fn replace(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let (temp, mut file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".axis-{}-{id}.tmp", std::process::id()));
        if temp == path {
            continue;
        }
        match File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn preserves_previous_file_after_short_write() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "axis-replace-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let path = root.join("苹果.aprint");
        replace(&path, |file| file.write_all(b"previous"))?;
        let failed = replace(&path, |file| {
            file.write_all(b"truncated")?;
            Err(io::Error::other("simulated short write"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&path)?, b"previous");
        assert_eq!(fs::read_dir(&root)?.count(), 1);
        replace(&path, |file| file.write_all(b"next"))?;
        assert_eq!(fs::read(&path)?, b"next");
        fs::remove_file(path)?;
        fs::remove_dir(root)
    }
}
