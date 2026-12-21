use crate::types::SortBy;
use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use walkdir::{DirEntry, WalkDir};

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

pub struct FileMeta {
    pub path: PathBuf,
    pub modified: u64,
    pub size: u64,
}

fn has_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

// Skips dotfiles/dot-dirs such as macOS `._foo.jpg` AppleDouble files and `.git`.
fn is_hidden(e: &DirEntry) -> bool {
    e.depth() > 0 && e.file_name().to_str().is_some_and(|s| s.starts_with('.'))
}

fn to_meta(e: DirEntry) -> Option<FileMeta> {
    if !e.file_type().is_file() || !has_image_ext(e.path()) {
        return None;
    }
    let meta = e.metadata().ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(FileMeta {
        path: e.into_path(),
        modified,
        size: meta.len(),
    })
}

pub fn scan(dir: &Path, sort_by: SortBy, recursive: bool) -> Result<Vec<FileMeta>, String> {
    if !dir.is_dir() {
        let msg = format!("Not a directory: {}", dir.display());
        log::error!("{msg}");
        return Err(msg);
    }

    let mut entries: Vec<FileMeta> = WalkDir::new(dir)
        .min_depth(1)
        .max_depth(if recursive { usize::MAX } else { 1 })
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| !is_hidden(e))
        .filter_map(|e| e.map_err(|err| log::debug!("scan: {err}")).ok())
        .filter_map(to_meta)
        .collect();

    match sort_by {
        SortBy::Name => entries.sort_by(|a, b| a.path.cmp(&b.path)),
        SortBy::NameDesc => entries.sort_by(|a, b| b.path.cmp(&a.path)),
        SortBy::Date => entries.sort_by_key(|b| std::cmp::Reverse(b.modified)),
        SortBy::DateOld => entries.sort_by_key(|a| a.modified),
        SortBy::Size => entries.sort_by_key(|b| std::cmp::Reverse(b.size)),
        SortBy::SizeAsc => entries.sort_by_key(|a| a.size),
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn names(entries: &[FileMeta], root: &Path) -> Vec<String> {
        entries
            .iter()
            .map(|e| {
                e.path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    fn fixture() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("sub/deeper")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        for f in [
            "b.png",
            "a.JPG",
            "notes.txt",
            "._a.jpg",
            "sub/c.webp",
            "sub/deeper/d.jpeg",
            ".hidden/e.png",
        ] {
            fs::write(root.join(f), b"x").unwrap();
        }
        fs::create_dir(root.join("folder.png")).unwrap();
        tmp
    }

    #[test]
    fn flat_scan_filters_and_sorts() {
        let tmp = fixture();
        let got = scan(tmp.path(), SortBy::Name, false).unwrap();
        assert_eq!(names(&got, tmp.path()), ["a.JPG", "b.png"]);
    }

    #[test]
    fn recursive_scan_skips_hidden() {
        let tmp = fixture();
        let got = scan(tmp.path(), SortBy::Name, true).unwrap();
        assert_eq!(
            names(&got, tmp.path()),
            ["a.JPG", "b.png", "sub/c.webp", "sub/deeper/d.jpeg"]
        );
    }

    #[test]
    fn missing_dir_errors() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(scan(&tmp.path().join("nope"), SortBy::Name, false).is_err());
    }
}
