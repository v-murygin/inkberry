//! What the program asks of root, and what comes of it.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use inkberry::system::{Progress, System, Wish};

const ASKED: Duration = Duration::from_secs(100);

/// An empty folder with one for the wishes in it.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("system-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(folder.join("wishes")).unwrap();
    folder
}

fn system(folder: &Path) -> System {
    System::new(folder.join("wishes"), folder.join("word"))
}

fn wishes(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder.join("wishes")).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.collect()
}

#[test]
fn only_the_service_of_the_installer_has_one() {
    let of = |folder: Option<&str>| System::of_service(folder.map(OsStr::new)).is_some();
    assert!(of(Some("/run/inkberry")));
    assert!(!of(None));
    // Nobody looks there.
    assert!(!of(Some("/run/other")));
}

#[test]
fn a_wish_is_an_empty_file() {
    for (wish, name) in [
        (Wish::Off, "off"),
        (Wish::Restart, "restart"),
        (Wish::Update, "update"),
    ] {
        assert_eq!(Wish::named(name), Some(wish));
        let folder = folder(name);
        let mut system = system(&folder);
        assert_eq!(system.progress(ASKED), None);
        system.ask(wish, ASKED);
        assert_eq!(wishes(&folder), [name]);
        assert_eq!(fs::read(folder.join("wishes").join(name)).unwrap(), b"");
        assert_eq!(system.progress(ASKED), Some(Progress::Waiting(wish)));
        // Nothing is asked twice, and nothing else meanwhile.
        for other in [Wish::Off, Wish::Restart, Wish::Update] {
            system.ask(other, ASKED + Duration::from_secs(1));
            assert_eq!(wishes(&folder), [name]);
        }
    }
    assert_eq!(Wish::named("other"), None);
}

#[test]
fn a_wish_that_nobody_takes_is_taken_back() {
    let folder = folder("back");
    let mut system = system(&folder);
    fs::write(folder.join("word"), "early\n").unwrap(); // of an earlier wish
    system.ask(Wish::Off, ASKED);
    system.take_back(ASKED + Duration::from_secs(14));
    assert_eq!(wishes(&folder), ["off"]);
    let late = ASKED + Duration::from_secs(15);
    assert_eq!(system.progress(late), Some(Progress::Waiting(Wish::Off)));
    system.take_back(late);
    assert_eq!(wishes(&folder), [""; 0]);
    assert_eq!(system.progress(late), Some(Progress::Failed(Wish::Off)));

    // One can try again. What root has taken is not taken back.
    system.ask(Wish::Restart, late);
    assert_eq!(wishes(&folder), ["restart"]);
    fs::write(folder.join("word"), "restart\n").unwrap();
    fs::remove_file(folder.join("wishes/restart")).unwrap();
    let later = late + Duration::from_secs(100);
    system.take_back(later);
    assert_eq!(system.progress(later), Some(Progress::Doing(Wish::Restart)));
}

#[test]
fn the_word_of_root_counts() {
    for (word, expected) in [
        ("off\n", Progress::Doing(Wish::Off)),
        ("early\n", Progress::Early),
        ("failed-off\n", Progress::Failed(Wish::Off)),
        ("what\n", Progress::Failed(Wish::Off)),
        ("", Progress::Failed(Wish::Off)),
    ] {
        let folder = folder("word");
        let mut system = system(&folder);
        // Of a time when another program ran.
        fs::write(folder.join("word"), word).unwrap();
        assert_eq!(system.progress(ASKED), None, "{word}");
        system.ask(Wish::Off, ASKED);
        fs::remove_file(folder.join("wishes/off")).unwrap();
        assert_eq!(system.progress(ASKED), Some(expected), "{word}");
        // Five minutes later the board has not only just started, and it is still there: whatever
        // was under way has come to nothing.
        let later = system.progress(ASKED + Duration::from_secs(300));
        assert_eq!(later, None, "{word}");
    }
}

/// An update replaces the program that has asked for it.
#[test]
fn the_word_about_an_update_outlives_the_program() {
    let folder = folder("word-of-update");
    for (word, expected) in [
        ("update\n", Progress::Doing(Wish::Update)),
        ("network\n", Progress::NoNetwork),
        ("terminal\n", Progress::NeedsComputer),
        ("back\n", Progress::WentBack),
        ("failed-update\n", Progress::Failed(Wish::Update)),
    ] {
        fs::write(folder.join("word"), word).unwrap();
        for now in [ASKED, ASKED + Duration::from_secs(24 * 3600)] {
            let after_start = system(&folder);
            assert_eq!(after_start.progress(now), Some(expected), "{word}");
        }
        let mut asked = system(&folder);
        asked.ask(Wish::Update, ASKED);
        let is_free = expected != Progress::Doing(Wish::Update);
        assert_eq!(wishes(&folder).len(), usize::from(is_free), "{word}");
        let _ = fs::remove_file(folder.join("wishes/update")); // root takes it
        assert_eq!(asked.progress(ASKED), Some(expected), "{word}");
    }
    for word in ["what\n", "early\n"] {
        fs::write(folder.join("word"), word).unwrap();
        let mut asked = system(&folder);
        assert_eq!(asked.progress(ASKED), None);
        asked.ask(Wish::Update, ASKED);
        fs::remove_file(folder.join("wishes/update")).unwrap();
        let failed = Some(Progress::Failed(Wish::Update));
        assert_eq!(asked.progress(ASKED), failed, "{word}");
    }

    // While it is under way, the board stays on.
    fs::write(folder.join("word"), "update\n").unwrap();
    let mut system = system(&folder);
    system.ask(Wish::Off, ASKED);
    assert_eq!(wishes(&folder), [""; 0]);
    assert_eq!(system.progress(ASKED), Some(Progress::Doing(Wish::Update)));
}

#[test]
fn a_wish_does_not_outlive_the_program() {
    let folder = folder("start");
    for name in ["off", "restart", "update"] {
        fs::write(folder.join("wishes").join(name), "").unwrap();
    }
    system(&folder);
    assert_eq!(wishes(&folder), [""; 0]);
}

#[test]
fn a_wish_that_cannot_be_written_has_failed() {
    let folder = folder("no-folder");
    let mut system = system(&folder);
    fs::remove_dir(folder.join("wishes")).unwrap();
    system.ask(Wish::Off, ASKED);
    assert_eq!(system.progress(ASKED), Some(Progress::Failed(Wish::Off)));
}
