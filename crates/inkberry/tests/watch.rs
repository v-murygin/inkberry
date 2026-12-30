use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use inkberry::watch::Watch;

/// A folder of its own for each test, with the files of a small plugin.
fn plugin(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("watch")
        .join(test);
    let _ = fs::remove_dir_all(&folder);
    for name in ["themes", "locales", "samples"] {
        fs::create_dir_all(folder.join(name)).unwrap();
    }
    fs::write(folder.join("plugin.toml"), "id = \"test\"").unwrap();
    fs::write(folder.join("template.html"), "<p>One</p>").unwrap();
    folder
}

fn answers<const N: usize>(watch: &mut Watch) -> [bool; N] {
    std::array::from_fn(|_| watch.changed())
}

#[test]
fn a_change_is_seen_once() {
    let folder = plugin("a_change_is_seen_once");
    let mut watch = Watch::new(vec![folder.clone()]);
    assert_eq!(answers(&mut watch), [false, false]);
    for name in [
        "template.html",
        "themes/x.html",
        "locales/en.json",
        "samples/x.json",
    ] {
        fs::write(folder.join(name), "something longer").unwrap();
        assert_eq!(answers(&mut watch), [false, true, false], "{name} written");
    }
    for name in [
        "template.html",
        "themes/x.html",
        "locales/en.json",
        "samples/x.json",
    ] {
        fs::remove_file(folder.join(name)).unwrap();
        assert_eq!(answers(&mut watch), [false, true, false], "{name} deleted");
    }
}

#[test]
fn other_files_do_not_matter() {
    let folder = plugin("other_files_do_not_matter");
    let mut watch = Watch::new(vec![folder.clone()]);
    for name in [".template.html.swp", "template.html~", "4913"] {
        fs::write(folder.join(name), "something").unwrap();
    }
    fs::create_dir(folder.join("folder")).unwrap();
    fs::create_dir(folder.join("folder.html")).unwrap();
    assert_eq!(answers(&mut watch), [false, false, false]);
}

#[test]
fn a_save_by_renaming_is_one_change() {
    let folder = plugin("a_save_by_renaming_is_one_change");
    let template = folder.join("template.html");
    let mut watch = Watch::new(vec![folder.clone()]);

    let new = folder.join("new");
    fs::write(&new, "<p>Two</p>").unwrap(); // as long as the old one
    let older = SystemTime::now() - Duration::from_secs(3600);
    let file = File::options().write(true).open(&new).unwrap();
    file.set_modified(older).unwrap();

    fs::remove_file(&template).unwrap();
    assert!(!watch.changed(), "the file is missing");
    fs::rename(&new, &template).unwrap();
    assert_eq!(answers(&mut watch), [false, true, false]);
}
