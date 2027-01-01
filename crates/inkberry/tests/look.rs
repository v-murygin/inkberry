//! Looking for the list and for new versions once a day.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hosts::Hosts;
use inkberry::others::disk::{finish, hash, sources};
use inkberry::others::look::{known, look};
use inkberry::others::{Around, Follow, From, Host, Look, Newer, News, Place, Repo, Source, Why};
use inkberry_core::app::Now;
use jiff::{Timestamp, ToSpan};
use serde_json::{Value, json};

const PLUGINS: &str = "https://github.com/example/plugins";
const MAIN: &[&str] = &["refs/heads/main"];

struct Board {
    folder: PathBuf,
    hosts: Hosts,
    /// The repository with the list.
    list_from: Option<&'static str>,
}

fn time(hours: i64) -> Option<Timestamp> {
    let start: Timestamp = "2026-12-30T09:00:00Z".parse().unwrap();
    Some(start + hours.hours())
}

fn manifest(id: &str, version: &str) -> Vec<u8> {
    let version = match version {
        "" => String::new(),
        version => format!("version = \"{version}\"\n"),
    };
    format!("id = \"{id}\"\napi = 1\nname = \"Rates\"\nupdate = \"1h\"\n{version}").into_bytes()
}

fn repo(id: &str) -> String {
    format!("github.com/mila-example/{id}")
}

impl Board {
    fn new(test: &str) -> Board {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("look-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        fs::create_dir_all(folder.join("plugins")).unwrap();
        Board {
            folder,
            hosts: Hosts::default(),
            list_from: None,
        }
    }

    /// The author makes a new commit.
    fn push(&self, repo: &str, id: &str, version: &str) -> String {
        let files = vec![("plugin.toml".to_owned(), manifest(id, version))];
        self.hosts.push(repo, MAIN, &files)
    }

    /// Installs a version from a commit of a repository on GitHub.
    fn install(&self, id: &str, version: &str, commit: &str, follow: Follow) {
        let path = format!("mila-example/{id}");
        let place = Place {
            repo: Repo {
                host: Host::GitHub,
                path,
            },
            follow,
            folder: String::new(),
        };
        let commit = commit.to_owned();
        self.put(id, version, Some((From::Link { place, commit }, false)));
    }

    /// Gives the hash of its files. `from`: None if it is copied by hand.
    fn put(&self, id: &str, version: &str, from: Option<(From, bool)>) -> String {
        let folder = self.folder.join("plugins").join(id);
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), manifest(id, version)).unwrap();
        fs::write(folder.join("template.html"), "<p>Rates</p>").unwrap();
        let sha256 = hash(&folder).unwrap();
        if let Some((from, listed)) = from {
            let source = Source {
                format: 1,
                sha256: sha256.clone(),
                date: None,
                listed,
                from,
            };
            finish(&folder, &source).unwrap();
        }
        sha256
    }

    /// Pushes a version, installs it, and forgets that somebody was asked.
    fn have(&self, id: &str, version: &str) {
        let commit = self.push(&repo(id), id, version);
        self.install(id, version, &commit, Follow::Head);
    }

    fn list(&self, plugins: &[Value], withdrawn: &[Value]) {
        let list = json!({ "format": 1, "plugins": plugins, "withdrawn": withdrawn });
        let list = list.to_string().into_bytes();
        let files = vec![("plugins.json".to_owned(), list)];
        let catalog = &["refs/heads/catalog"];
        self.hosts
            .push("github.com/example/plugins", catalog, &files);
    }

    fn around<T>(&self, wall: Option<Timestamp>, go: impl FnOnce(&Around) -> T) -> T {
        let plugins = self.folder.join("plugins");
        go(&Around {
            plugins: &plugins,
            installed: &sources(&plugins),
            news: &News::default(),
            program: "0.3.0".parse().unwrap(),
            lang: "en",
            now: Now {
                steady: Duration::ZERO,
                wall,
            },
            fetch: &self.hosts,
            draw: &|_| panic!("a look draws nothing"),
        })
    }

    fn look(&self, what: Look, wall: Option<Timestamp>) -> News {
        let news = self.around(wall, |around| {
            look(what, around, &self.folder, self.list_from)
        });
        if wall.is_some() {
            // The same after a restart.
            assert_eq!(
                self.around(None, |around| known(around, &self.folder)),
                news
            );
        }
        news
    }

    fn daily(&self, hours: i64) -> News {
        self.look(Look::Daily, time(hours))
    }

    /// How often somebody was asked since the last time.
    fn asked(&self) -> usize {
        self.hosts.asked().len()
    }
}

fn newer(id: &str, version: &str) -> BTreeMap<String, Newer> {
    let version = version.parse().ok();
    [(id.to_owned(), Newer { version })].into()
}

fn only(id: &str) -> BTreeSet<String> {
    [id.to_owned()].into()
}

#[test]
fn at_most_once_a_day() {
    let board = Board::new("day");
    board.have("rates", "1.0.0");
    assert_eq!(board.look(Look::Daily, None), News::default());
    assert_eq!(board.asked(), 0, "never without a clock");
    assert_eq!(board.daily(100), News::default());
    assert_eq!(board.asked(), 1);
    board.push(&repo("rates"), "rates", "1.1.0");
    assert_eq!(board.daily(123), News::default());
    assert_eq!(board.asked(), 0);
    assert_eq!(board.daily(124).newer, newer("rates", "1.1.0"));
    // The clock was in the future.
    board.asked();
    board.daily(0);
    assert_eq!(board.asked(), 1);
    board.daily(1);
    assert_eq!(board.asked(), 0);
}

#[test]
fn after_no_answer_an_hour() {
    let mut board = Board::new("hour");
    board.list_from = Some(PLUGINS);
    board.list(&[], &[]);
    board.hosts.silence(&["raw.githubusercontent.com"]);
    let quiet = News {
        is_silent: true,
        ..News::default()
    };
    assert_eq!(board.daily(0), quiet);
    assert_eq!(board.asked(), 1);
    let soon = time(1).unwrap() - 1.second();
    assert_eq!(board.look(Look::Daily, Some(soon)), quiet);
    assert_eq!(board.asked(), 0);
    board.hosts.silence(&[]);
    assert_eq!(board.daily(1), News::default());
    assert_eq!(board.asked(), 1);
    board.daily(2);
    assert_eq!(board.asked(), 0);
}

/// 0.1.0 had its list in another repository and did not note which.
#[test]
fn a_list_from_elsewhere_is_fetched_at_once() {
    let mut board = Board::new("elsewhere");
    board.list_from = Some(PLUGINS);
    board.list(&[], &[]);
    let before = time(0).unwrap();
    let looked =
        json!({ "at": before, "is_silent": false, "is_list_silent": false, "plugins": {} });
    fs::write(board.folder.join("looked.json"), looked.to_string()).unwrap();
    board.daily(1);
    assert_eq!(board.asked(), 1);
    board.daily(2);
    assert_eq!(board.asked(), 0);
}

#[test]
fn a_press_asks_at_once() {
    let mut board = Board::new("press");
    board.list_from = Some(PLUGINS);
    board.list(&[], &[]);
    for id in ["plants", "rates"] {
        board.have(id, "1.0.0");
    }
    board.daily(0);
    assert_eq!(board.asked(), 3);
    let now = time(0).unwrap();
    let one = || Look::One("rates".to_owned());
    for (what, seconds, count) in [
        (Look::Now, 59, 0),
        (Look::Now, 60, 3),
        (one(), 119, 0),
        (one(), 120, 1),
        (Look::Now, 121, 3),
        (Look::Daily, 3 * 3600, 0),
    ] {
        board.look(what.clone(), Some(now + seconds.seconds()));
        assert_eq!(board.asked(), count, "{what:?} after {seconds} seconds");
    }
    // Who presses hears that it was in vain.
    assert!(board.look(Look::Now, None).is_silent);
    assert_eq!(board.look(one(), None).silent, only("rates"));
    assert_eq!(board.asked(), 0);
}

#[test]
fn nothing_to_ask_asks_nobody() {
    let board = Board::new("nothing");
    board.put("card", "1.0.0", None);
    for what in [Look::Daily, Look::Now, Look::One("card".to_owned())] {
        assert_eq!(board.look(what, time(0)), News::default());
    }
    assert_eq!(board.asked(), 0);
    assert!(!board.folder.join("looked.json").exists());
}

#[test]
fn the_same_commit_asks_nothing_more() {
    let board = Board::new("same");
    board.have("rates", "1.0.0");
    board.push(&repo("rates"), "rates", "1.1.0");
    assert_eq!(board.daily(0).newer.len(), 1);
    assert_eq!(board.asked(), 2);
    assert_eq!(board.daily(24).newer, newer("rates", "1.1.0"));
    assert_eq!(board.asked(), 1, "its manifest is known");
    // Installed: what was known of the version before is over.
    board.have("rates", "1.2.0");
    assert_eq!(board.daily(25), News::default());
}

#[test]
fn only_a_higher_version_is_an_update() {
    let board = Board::new("higher");
    board.have("rates", "1.9.0");
    for (number, (version, is_newer)) in [
        ("1.9.0", false),
        ("1.10.0", true),
        ("2.0.0", true),
        ("1.9.0", false),
    ]
    .into_iter()
    .enumerate()
    {
        board.push(&repo("rates"), "rates", version);
        let news = board.daily(24 * number as i64);
        assert_eq!(
            news.newer,
            if is_newer {
                newer("rates", version)
            } else {
                BTreeMap::new()
            }
        );
        assert!(news.older.is_empty());
    }
    // Half a manifest, or that of another plugin.
    let half = vec![("plugin.toml".to_owned(), b"id = ".to_vec())];
    board.hosts.push(&repo("rates"), MAIN, &half);
    assert_eq!(board.daily(200), News::default());
    board.push(&repo("rates"), "other", "3.0.0");
    assert_eq!(board.daily(300), News::default());
}

#[test]
fn a_lower_version_is_told_apart() {
    let board = Board::new("lower");
    board.have("rates", "1.2.0");
    board.push(&repo("rates"), "rates", "1.1.0");
    let news = board.daily(0);
    assert!(news.newer.is_empty());
    assert_eq!(
        news.older,
        [("rates".to_owned(), "1.1.0".parse().unwrap())].into()
    );
}

#[test]
fn without_versions_a_commit_counts() {
    for (test, own, theirs) in [
        ("none", "", ""),
        ("own", "1.0.0", ""),
        ("theirs", "", "1.0.0"),
    ] {
        let board = Board::new(&format!("without-{test}"));
        board.have("rates", own);
        assert_eq!(board.daily(0), News::default(), "{test}");
        board.push(&repo("rates"), "rates", theirs);
        assert_eq!(board.daily(24).newer, newer("rates", ""), "{test}");
    }
}

fn entry(id: &str, version: &str, sha256: &str) -> Value {
    json!({
        "id": id, "link": "https://codeberg.org/mila-example/moved",
        "commit": "ab".repeat(20), "sha256": sha256, "version": version,
        "author": "Mila Brandt", "licence": "MIT", "category": "finance",
        "name": { "en": "Rates" }, "about": { "en": "What a euro is worth." },
        "may": {}, "picture": format!("{id}-1a2b3c4d.png"),
    })
}

#[test]
fn a_listed_plugin_follows_the_list() {
    let mut board = Board::new("listed");
    board.list_from = Some(PLUGINS);
    let place = Place {
        repo: Repo {
            host: Host::GitHub,
            path: "mila-example/rates".to_owned(),
        },
        follow: Follow::Head,
        folder: String::new(),
    };
    let commit = board.push(&repo("rates"), "rates", "3.0.0");
    let hash = board.put("rates", "1.0.0", Some((From::Link { place, commit }, true)));
    let other = "cd".repeat(32);
    let list = "raw.githubusercontent.com/example/plugins/catalog/plugins.json";
    for (number, (entries, expected)) in [
        (vec![entry("rates", "1.0.0", &hash)], BTreeMap::new()),
        (vec![entry("rates", "1.0.0", &other)], BTreeMap::new()),
        (
            vec![entry("rates", "1.1.0", &other)],
            newer("rates", "1.1.0"),
        ),
        (vec![entry("plants", "1.1.0", &other)], BTreeMap::new()),
    ]
    .into_iter()
    .enumerate()
    {
        board.list(&entries, &[]);
        assert_eq!(board.daily(24 * number as i64).newer, expected);
        assert_eq!(board.hosts.asked(), [list], "its repository is not asked");
    }
    // A press on its page asks for the list as well.
    let one = || Look::One("rates".to_owned());
    board.list(&[entry("rates", "1.2.0", &other)], &[]);
    assert_eq!(board.look(one(), time(100)).newer, newer("rates", "1.2.0"));
    board.hosts.silence(&["raw.githubusercontent.com"]);
    let news = board.look(one(), time(101));
    assert_eq!(
        (news.newer, news.silent),
        (newer("rates", "1.2.0"), only("rates"))
    );
}

/// In 0.1.0 the list named a folder in the repository of the program.
#[test]
fn a_plugin_from_the_first_list_follows_the_new_one() {
    let mut board = Board::new("first-list");
    board.list_from = Some(PLUGINS);
    let place = Place {
        repo: Repo {
            host: Host::GitHub,
            path: "example/inkberry".to_owned(),
        },
        follow: Follow::Branch("main".to_owned()),
        folder: "examples/rates".to_owned(),
    };
    let commit = "ab".repeat(20);
    board.put("rates", "1.0.0", Some((From::Link { place, commit }, true)));
    board.list(&[entry("rates", "1.1.0", &"cd".repeat(32))], &[]);
    let news = board.daily(0);
    assert_eq!(news.newer, newer("rates", "1.1.0"));
    assert!(news.gone.is_empty() && news.silent.is_empty());
}

#[test]
fn a_tag_and_a_file_follow_nothing() {
    let board = Board::new("nothing-to-follow");
    let commit = board.push(&repo("rates"), "rates", "1.0.0");
    board.install("rates", "1.0.0", &commit, Follow::Tag("v1".to_owned()));
    let name = "card.zip".to_owned();
    board.put("card", "1.0.0", Some((From::File { name }, false)));
    board.push(&repo("rates"), "rates", "2.0.0");
    assert_eq!(board.daily(0), News::default());
    assert_eq!(board.asked(), 0);
}

#[test]
fn a_release_is_followed() {
    let board = Board::new("latest");
    let files = |version| vec![("plugin.toml".to_owned(), manifest("rates", version))];
    let commit = board
        .hosts
        .push(&repo("rates"), &["refs/tags/v1"], &files("1.0.0"));
    board.install("rates", "1.0.0", &commit, Follow::Latest);
    board.push(&repo("rates"), "rates", "3.0.0");
    assert_eq!(board.daily(0), News::default(), "what is not released yet");
    board
        .hosts
        .push(&repo("rates"), &["refs/tags/v2"], &files("2.0.0"));
    assert_eq!(board.daily(24).newer, newer("rates", "2.0.0"));
}

#[test]
fn a_silent_host_is_asked_once() {
    let board = Board::new("silent");
    let ids = ["clock", "plants", "rates"];
    for id in ids {
        board.have(id, "1.0.0");
    }
    board.push(&repo("rates"), "rates", "1.1.0");
    assert_eq!(board.daily(0).newer.len(), 1);
    board.asked();
    board.hosts.silence(&["github.com"]);
    let news = board.daily(24);
    assert_eq!(board.asked(), 1);
    assert_eq!(news.silent, ids.map(str::to_owned).into());
    assert_eq!(news.newer, newer("rates", "1.1.0"), "what is known stays");
    board.hosts.silence(&[]);
    assert!(board.daily(25).silent.is_empty());
}

#[test]
fn a_repository_that_is_gone_is_said() {
    let board = Board::new("gone");
    for id in ["plants", "rates"] {
        board.have(id, "1.0.0");
    }
    board.push(&repo("rates"), "rates", "1.1.0");
    board.daily(0);
    board.hosts.remove(&repo("rates"));
    let news = board.daily(24);
    assert_eq!((&news.gone, news.newer.len()), (&only("rates"), 0));
    assert!(news.silent.is_empty());
    // It has come back.
    board.push(&repo("rates"), "rates", "1.2.0");
    let news = board.daily(48);
    assert_eq!((news.gone.len(), news.newer), (0, newer("rates", "1.2.0")));
}

#[test]
fn an_installed_plugin_can_be_withdrawn() {
    let mut board = Board::new("withdrawn");
    board.list_from = Some(PLUGINS);
    for id in ["plants", "rates"] {
        board.have(id, "1.0.0");
    }
    let hash = board.put("card", "1.0.0", None);
    board.put("clock", "1.0.0", None);
    let link = "https://github.com/Mila-Example/rates";
    board.list(
        &[],
        &[
            json!({ "sha256": hash, "why": "broken" }),
            json!({ "link": link, "why": "harmful" }),
        ],
    );
    let expected = [("card", Why::Broken), ("rates", Why::Harmful)];
    let expected = expected.map(|(id, why)| (id.to_owned(), why)).into();
    assert_eq!(board.daily(0).withdrawn, expected);
    // Without the internet the warning stays.
    board
        .hosts
        .silence(&["raw.githubusercontent.com", "github.com"]);
    assert_eq!(board.daily(24).withdrawn, expected);
}
