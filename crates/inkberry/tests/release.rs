//! Whether a newer version is out, with a GitHub that the tests play.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use inkberry::fetch::{ErrorKind, Fetch, FetchError, FetchRequest};
use inkberry::release::{Version, newest};
use inkberry::store::Store;
use inkberry_core::manifest::Format;
use jiff::{SignedDuration, Timestamp};

const PROJECT: &str = "https://github.com/example/inkberry";

struct GitHub {
    answer: Result<String, ErrorKind>,
    requests: Mutex<Vec<FetchRequest>>,
}

impl Fetch for GitHub {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        self.requests.lock().unwrap().push(request.clone());
        let answer = self.answer.clone().map(String::into_bytes);
        answer.map_err(|kind| FetchError {
            kind,
            text: String::new(),
        })
    }
}

impl GitHub {
    fn new(answer: Result<String, ErrorKind>) -> GitHub {
        GitHub {
            answer,
            requests: Mutex::default(),
        }
    }

    fn with(tag: &str) -> GitHub {
        GitHub::new(Ok(format!(r#"{{ "draft": false, "tag_name": "{tag}" }}"#)))
    }

    /// How many there were since the last look.
    fn requests(&self) -> usize {
        self.requests.lock().unwrap().drain(..).count()
    }
}

fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("release-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    folder
}

fn after(hours: i64) -> Option<Timestamp> {
    let start: Timestamp = "2026-12-29T07:15:00Z".parse().unwrap();
    Some(start + SignedDuration::from_hours(hours))
}

#[test]
fn newer_or_not() {
    let own: Version = "0.9.1".parse().unwrap();
    let ask = |github: GitHub| {
        let store = Store::open(&folder("newer")).unwrap();
        newest(PROJECT, &store, after(0), &github)
    };
    for (tag, is_newer) in [("v0.1.0", false), ("v0.2.0", false), ("v0.10.0", true)] {
        let version = ask(GitHub::with(tag)).unwrap();
        assert_eq!(version > own, is_newer, "{tag}");
    }
    assert_eq!(ask(GitHub::with("v0.9.1")), Some(own));
    for tag in [
        "nightly",
        "",
        "v1.2",
        "v1.2.3.4",
        "v1.2.3-rc1",
        "v+1.2.3",
        "v1..3",
    ] {
        assert_eq!(ask(GitHub::with(tag)), None, "{tag}");
    }
    assert_eq!(ask(GitHub::new(Ok("<html>".to_owned()))), None);
    assert_eq!(ask(GitHub::new(Ok("{}".to_owned()))), None);
    for kind in [ErrorKind::Status(404), ErrorKind::NoAnswer] {
        assert_eq!(ask(GitHub::new(Err(kind))), None);
    }
}

#[test]
fn github_is_asked_once_a_day() {
    let folder = folder("daily");
    let store = Store::open(&folder).unwrap();
    let github = GitHub::with("v1.2.3");
    for project in ["", "https://example.com/example/inkberry", "inkberry"] {
        assert_eq!(newest(project, &store, after(0), &github), None);
    }
    assert_eq!(newest(PROJECT, &store, None, &github), None); // no clock
    assert_eq!(github.requests(), 0);

    let silent = GitHub::new(Err(ErrorKind::NoAnswer));
    assert_eq!(newest(PROJECT, &store, after(0), &silent), None);
    let request = silent.requests.lock().unwrap().remove(0);
    let address = "https://api.github.com/repos/example/inkberry/releases/latest";
    assert_eq!((&*request.url, request.format), (address, Format::Json));
    assert_eq!(request.largest, 64 * 1024);
    let [site] = &request.sites[..] else {
        panic!("{:?}", request.sites)
    };
    assert_eq!(
        (site.https, &*site.host, site.port),
        (true, "api.github.com", 443)
    );
    assert_eq!(newest(PROJECT, &store, after(23), &github), None);
    assert_eq!(github.requests(), 0);

    let version = "1.2.3".parse().ok();
    assert_eq!(newest(PROJECT, &store, after(24), &github), version);
    assert_eq!(newest(PROJECT, &store, after(25), &github), version);
    let restarted = Store::open(&folder).unwrap();
    assert_eq!(newest(PROJECT, &restarted, after(47), &github), version);
    assert_eq!(newest(PROJECT, &restarted, None, &github), version);
    assert_eq!(github.requests(), 1);
    // What was known stays known.
    assert_eq!(newest(PROJECT, &store, after(48), &silent), version);
    assert_eq!(silent.requests(), 1);

    // The file is from the future now, and then damaged.
    assert_eq!(newest(PROJECT, &store, after(1), &silent), None);
    assert_eq!(silent.requests(), 1);
    fs::write(folder.join("newest.json"), "{ \"at\":").unwrap();
    assert_eq!(newest(PROJECT, &store, after(2), &github), version);
    assert_eq!(github.requests(), 1);

    fs::remove_dir_all(&folder).unwrap(); // nothing can be written
    assert_eq!(newest(PROJECT, &store, after(100), &github), None);
    assert_eq!(github.requests(), 0);
}

/// Needs some time for its answer.
struct Slow(GitHub);

impl Fetch for Slow {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        thread::sleep(Duration::from_millis(200));
        self.0.fetch(request)
    }
}

#[test]
fn two_pages_at_once_are_one_question() {
    let folder = folder("once");
    let github = Slow(GitHub::with("v1.2.3"));
    let ask = || {
        let store = Store::open(&folder).unwrap();
        newest(PROJECT, &store, after(0), &github)
    };
    let versions = thread::scope(|scope| {
        let asking = [0; 4].map(|_| scope.spawn(ask));
        asking.map(|its| its.join().unwrap())
    });
    assert_eq!(
        versions,
        ["1.2.3".parse().ok(); 4],
        "none of them too early"
    );
    assert_eq!(github.0.requests(), 1);
}
