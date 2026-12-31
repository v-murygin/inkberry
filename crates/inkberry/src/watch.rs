//! Notices that files of plugins have changed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ENDINGS: [&str; 6] = ["toml", "html", "js", "py", "svg", "json"];

/// Path, time and size of every file.
type Files = BTreeSet<(PathBuf, SystemTime, u64)>;

pub struct Watch {
    folders: Vec<PathBuf>,
    reported: Files,
    /// Those of the last call.
    seen: Files,
}

impl Watch {
    /// Watches plugins, and the folder of a list.
    pub fn new(folders: Vec<PathBuf>) -> Watch {
        let files = files(&folders);
        Watch {
            folders,
            reported: files.clone(),
            seen: files,
        }
    }

    /// Whether files have changed since this was last true. A change counts from the second call
    /// that finds the same files, because an editor may take a moment to replace one.
    pub fn changed(&mut self) -> bool {
        let files = files(&self.folders);
        let changed = files == self.seen && files != self.reported;
        if changed {
            self.reported = files.clone();
        }
        self.seen = files;
        changed
    }
}

fn files(folders: &[PathBuf]) -> Files {
    let folders = folders.iter();
    folders
        .flat_map(|folder| {
            [
                folder.clone(),
                folder.join("locales"),
                folder.join("samples"),
                folder.join("themes"),
            ]
        })
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|entry| describe(&entry.path()))
        .collect()
}

/// None for other files, and for one that has just gone.
fn describe(path: &Path) -> Option<(PathBuf, SystemTime, u64)> {
    if !ENDINGS.contains(&path.extension()?.to_str()?) {
        return None;
    }
    let file = fs::metadata(path).ok()?;
    if !file.is_file() {
        return None;
    }
    Some((path.to_owned(), file.modified().ok()?, file.len()))
}
