//! Plugins on the memory card: aside, in their place, and gone. At every moment either the old or
//! the new one is whole, and `tidy_up` finds it after a loss of power.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use ring::digest::{Context, SHA256};

use super::{Fault, Source};
use crate::plugins::{LARGEST_TOGETHER, MOST_PLUGINS, files, read_bytes, subfolders};
use crate::web::auth::{hex, random};

/// Beside the files of a plugin.
const SOURCE: &str = ".source.json";
const LARGEST_SOURCE: u64 = 16 << 10;
/// In front of the names of hidden folders in `plugins/`: what is not installed yet, the plugin
/// before an update, and what is being deleted. A name after it is that of the plugin.
const NEW: &str = ".new-";
const OLD: &str = ".old-";
const GONE: &str = ".gone-";

/// A hidden folder in `plugins/` for what is not installed yet. It is deleted when this is dropped.
pub struct Aside {
    folder: PathBuf,
}

impl Aside {
    pub fn new(plugins: &Path) -> io::Result<Aside> {
        let folder = plugins.join(format!("{NEW}{}", hex(&random::<8>())));
        fs::create_dir_all(&folder)?;
        Ok(Aside { folder })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where an archive goes before it is read.
    pub fn archive(&self) -> PathBuf {
        self.folder.join("archive")
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder); // what stays goes at the next start
    }
}

/// The hash of a plugin's files, as hexadecimal digits: SHA-256 of the path of each, a zero byte, its
/// length as 8 bytes with the highest first, and its content, in the order of the paths. It is the
/// same in all versions of Inkberry.
pub fn hash(folder: &Path) -> io::Result<String> {
    let mut hash = Context::new(&SHA256);
    for (path, size) in files(folder).map_err(io::Error::other)? {
        hash.update(path.as_bytes());
        hash.update(&[0]);
        hash.update(&size.to_be_bytes());
        hash.update(&fs::read(folder.join(path))?);
    }
    Ok(hex(hash.finish().as_ref()))
}

/// Where the copied plugins come from, the refused ones as well, by the names of their folders. None:
/// copied by hand.
pub fn sources(plugins: &Path) -> BTreeMap<String, Option<Source>> {
    // The loader has said why a folder cannot be read.
    let folders = subfolders(plugins).unwrap_or_default().into_iter();
    let sources = folders.filter_map(|folder| {
        let source = read_bytes(&folder.join(SOURCE), LARGEST_SOURCE).ok();
        let source = source.and_then(|json| serde_json::from_slice(&json).ok());
        Some((folder.file_name()?.to_string_lossy().into_owned(), source))
    });
    sources.collect()
}

/// Writes `.source.json` and has the card keep every file, so that the keeper need not wait for it.
pub fn finish(folder: &Path, source: &Source) -> io::Result<()> {
    fn keep(folder: &Path) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            match entry.file_type()?.is_dir() {
                true => keep(&entry.path())?,
                false => File::open(entry.path())?.sync_all()?,
            }
        }
        File::open(folder)?.sync_all()
    }
    fs::write(folder.join(SOURCE), serde_json::to_vec(source)?)?;
    keep(folder)
}

/// Ends what a loss of power has interrupted. Before anything reads the plugins. The error is the
/// first one; everything else is done all the same.
pub fn tidy_up(plugins: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(plugins) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let names = entries.map(|entry| Ok(entry?.file_name()));
    let mut result = Ok(());
    for name in names.collect::<io::Result<Vec<_>>>()? {
        let name = name.to_string_lossy();
        let path = plugins.join(&*name);
        let done = if name.starts_with(NEW) || name.starts_with(GONE) {
            remove(&path)
        } else if let Some(id) = name.strip_prefix(OLD) {
            match is_there(&plugins.join(id)) {
                true => remove(&path),
                false => rename(&path, &plugins.join(id)),
            }
        } else {
            Ok(())
        };
        result = result.and(done);
    }
    result.and_then(|()| keep_names(plugins))
}

/// Puts the plugin in the folder `from` in the place of the installed one, if there is one. After an
/// error that one is back, except if the card refuses this too. `clear` comes afterwards.
pub fn swap_in(plugins: &Path, id: &str, from: &Path) -> io::Result<()> {
    let (place, old) = (plugins.join(id), plugins.join(format!("{OLD}{id}")));
    let is_update = is_there(&place);
    if is_update {
        remove(&old)?;
        rename(&place, &old)?;
    }
    let done = rename(from, &place).and_then(|()| keep_names(plugins));
    if done.is_err() {
        let _ = rename(&place, from); // an error means that it is still there
        if is_update {
            rename(&old, &place)?;
        }
    }
    done
}

/// After an error the plugin is still there. `clear` comes afterwards.
pub fn take_out(plugins: &Path, id: &str) -> io::Result<()> {
    let (place, gone) = (plugins.join(id), plugins.join(format!("{GONE}{id}")));
    remove(&gone)?;
    rename(&place, &gone)?;
    let done = keep_names(plugins);
    if done.is_err() {
        rename(&gone, &place)?;
    }
    done
}

/// Deletes what `swap_in` and `take_out` have put aside. If it fails, the next one does it, or the
/// next start.
pub fn clear(plugins: &Path, id: &str) -> io::Result<()> {
    let [old, gone] = [OLD, GONE].map(|start| remove(&plugins.join(format!("{start}{id}"))));
    old.and(gone)
}

/// How many plugins by others there are, and their bytes together.
pub fn room(plugins: &Path) -> io::Result<(usize, u64)> {
    let folders = subfolders(plugins)?;
    // One that is refused does not stay in the memory.
    let sizes = folders.iter().filter_map(|folder| files(folder).ok());
    let bytes = sizes.flat_map(BTreeMap::into_values).sum();
    Ok((folders.len(), bytes))
}

/// Whether the plugin in `folder` can be installed beside those of others, or in place of the one that
/// has its id.
pub fn has_room(plugins: &Path, id: &str, folder: &Path) -> io::Result<bool> {
    let (count, bytes) = room(plugins)?;
    let place = plugins.join(id);
    let size = |folder| files(folder).map_or(0, |files| files.into_values().sum::<u64>());
    let (old, new) = (size(&place), size(folder));
    let is_update = is_there(&place);
    let fits = bytes - old + new <= LARGEST_TOGETHER || is_update && new <= old;
    Ok((is_update || count < MOST_PLUGINS) && fits)
}

/// What a page says when the card does not do its work.
pub fn fault(error: &io::Error) -> Fault {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Fault::CardFull,
        _ => Fault::Failed(error.to_string()),
    }
}

/// Also if it is a link that leads nowhere.
fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    tests::power(None)?;
    fs::rename(from, to)
}

/// A folder with everything in it. Of a link only itself, and never what it leads to.
fn remove(path: &Path) -> io::Result<()> {
    if !is_there(path) {
        return Ok(());
    }
    #[cfg(test)]
    tests::power(Some(path))?;
    fs::remove_dir_all(path)
}

/// Has the card keep the names in a folder as they are now.
fn keep_names(folder: &Path) -> io::Result<()> {
    #[cfg(test)]
    tests::power(None)?;
    File::open(folder)?.sync_all()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        /// How many steps go well before the power is gone. From then on nothing works.
        static STEPS: Cell<usize> = const { Cell::new(usize::MAX) };
    }

    /// Before each step. `removed`: what would be deleted; without power a part of it is.
    pub fn power(removed: Option<&Path>) -> io::Result<()> {
        match STEPS.get() {
            usize::MAX => Ok(()),
            0 => Err(io::Error::other("no power")),
            1 => {
                STEPS.set(0);
                if let Some(folder) = removed {
                    fs::remove_file(folder.join("plugin.toml"))?;
                }
                Err(io::Error::other("no power"))
            }
            steps => {
                STEPS.set(steps - 1);
                Ok(())
            }
        }
    }

    fn folder(test: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("disk-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A folder with two files that say which version it is.
    fn plugin(folder: &Path, version: &str) {
        fs::create_dir_all(folder.join("locales")).unwrap();
        for file in ["plugin.toml", "locales/en.json"] {
            fs::write(folder.join(file), version).unwrap();
        }
    }

    /// Which version is in `plugins/rates`, whole. None: none. Nothing else is there.
    fn installed(plugins: &Path) -> Option<String> {
        let entries = fs::read_dir(plugins).unwrap();
        let names: Vec<_> = entries.map(|its| its.unwrap().file_name()).collect();
        if names.is_empty() {
            return None;
        }
        assert_eq!(names, ["rates"]);
        let read = |file| fs::read_to_string(plugins.join("rates").join(file)).unwrap();
        assert_eq!(read("plugin.toml"), read("locales/en.json"));
        Some(read("plugin.toml"))
    }

    /// Does this with the power going at each of its steps, and then starts again. Gives what is
    /// installed after each.
    fn cut(test: &str, old: bool, go: fn(&Path) -> io::Result<()>) -> Vec<Option<String>> {
        let mut all = Vec::new();
        loop {
            let plugins = folder(test);
            if old {
                plugin(&plugins.join("rates"), "old");
            }
            plugin(&plugins.join(".new-1/0"), "new");
            STEPS.set(all.len() + 1);
            let done = go(&plugins);
            let is_whole = STEPS.replace(usize::MAX) > 0;
            assert_eq!(done.is_ok(), is_whole);
            tidy_up(&plugins).unwrap();
            all.push(installed(&plugins));
            if is_whole {
                return all;
            }
        }
    }

    #[test]
    fn every_moment_of_a_swap_can_be_the_last() {
        let install = |plugins: &Path| {
            swap_in(plugins, "rates", &plugins.join(".new-1/0"))?;
            clear(plugins, "rates")
        };
        let [old, new] = ["old", "new"].map(|version| Some(version.to_owned()));
        // The new one is in its place, and its name is kept.
        assert_eq!(
            cut("cut-first", false, install),
            [None, new.clone(), new.clone()]
        );
        // The old one is put aside, the new one comes, the names are kept, the old one goes.
        let update = [&old, &old, &new, &new, &new].map(Clone::clone);
        assert_eq!(cut("cut-update", true, install), update);
        let delete = |plugins: &Path| {
            take_out(plugins, "rates")?;
            clear(plugins, "rates")
        };
        assert_eq!(cut("cut-delete", true, delete), [old, None, None, None]);
    }

    #[test]
    fn the_start_can_be_cut_too() {
        for step in 1..10 {
            let plugins = folder("cut-start");
            plugin(&plugins.join(".old-rates"), "old");
            plugin(&plugins.join(".new-1/0"), "new");
            plugin(&plugins.join(".gone-plants"), "gone");
            STEPS.set(step);
            let _ = tidy_up(&plugins); // the power may be gone
            STEPS.set(usize::MAX);
            tidy_up(&plugins).unwrap();
            assert_eq!(installed(&plugins).as_deref(), Some("old"));
        }
    }
}
