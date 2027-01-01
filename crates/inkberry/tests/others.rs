//! Plugins by other people, from what somebody wants to the folder on the card.

#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::body::Bytes;
use hosts::{Files, Hosts, tar};
use inkberry::others::disk::{Aside, sources, swap_in};
use inkberry::others::{
    Around, Entry, Fault, Follow, From, Host, List, News, Place, Repo, Seen, Source, Staged,
    Wanted, Why, Withdrawn, check, draw,
};
use inkberry_core::app::{Now, Setup};
use inkberry_core::manifest::Category;
use inkberry_core::panel::known;
use inkberry_core::rights::Rights;
use inkberry_core::settings::Settings;

/// As it stands on the cards of others: this form can only grow.
const SOURCE: &str = r#"{
  "format": 1, "sha256": "ab12", "date": "2026-12-28", "listed": true,
  "from": { "link": {
    "host": "github.com", "path": "mila-example/inkberry-rates", "folder": "",
    "follow": { "branch": "main" }, "commit": "0123456789abcdef0123456789abcdef01234567"
  } }
}"#;
const FILE: &str = r#"{
  "format": 1, "sha256": "cd34", "date": null, "listed": false,
  "from": { "file": { "name": "solar-roof.zip" } }
}"#;

fn place(host: Host, path: &str, folder: &str) -> Place {
    Place {
        repo: Repo {
            host,
            path: path.to_owned(),
        },
        follow: Follow::Head,
        folder: folder.to_owned(),
    }
}

#[test]
fn where_a_plugin_comes_from_is_kept() {
    let source: Source = serde_json::from_str(SOURCE).unwrap();
    let From::Link { place, commit } = &source.from else {
        panic!("{source:?}")
    };
    assert_eq!(place.repo.host, Host::GitHub);
    assert_eq!(place.repo.path, "mila-example/inkberry-rates");
    assert_eq!(place.follow, Follow::Branch("main".to_owned()));
    assert_eq!((commit.len(), source.listed), (40, true));
    for text in [SOURCE, FILE] {
        let source: Source = serde_json::from_str(text).unwrap();
        let expected: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_value(&source).unwrap(), expected);
    }
    for (follow, json) in [
        (Follow::Head, r#""head""#),
        (Follow::Latest, r#""latest""#),
        (Follow::Tag("v1".to_owned()), r#"{"tag":"v1"}"#),
    ] {
        assert_eq!(serde_json::to_string(&follow).unwrap(), json);
    }
    for host in Host::ALL {
        assert_eq!(serde_json::to_value(host).unwrap(), host.name());
    }
}

#[test]
fn a_place_is_a_host_a_repository_and_a_folder() {
    let own = place(Host::GitHub, "Mila-Example/rates", "plugin");
    let mut same = place(Host::GitHub, "mila-example/Rates", "plugin");
    same.follow = Follow::Latest;
    assert!(own.is_same(&same));
    for other in [
        place(Host::GitLab, "mila-example/rates", "plugin"),
        place(Host::GitHub, "jo-example/rates", "plugin"),
        place(Host::GitHub, "mila-example/rates", "Plugin"),
        place(Host::GitHub, "mila-example/rates", ""),
    ] {
        assert!(!own.is_same(&other), "{other:?}");
    }
}

#[test]
fn a_form_says_what_its_page_has_shown() {
    let source: Source = serde_json::from_str(FILE).unwrap();
    let sources = BTreeMap::from([
        ("rates".to_owned(), Some(source)),
        ("card".to_owned(), None),
    ]);
    for (id, word) in [("rates", "cd34"), ("card", "by-hand"), ("new", "none")] {
        let seen = Seen::now(&sources, id);
        assert_eq!(seen.word(), word);
        assert_eq!(Seen::of(word), seen);
    }
}

/// A plugin without a script. `more` stands in its manifest.
fn plugin(id: &str, more: &str) -> Files {
    let manifest = format!(
        "id = \"{id}\"\napi = 1\nname = \"t:name\"\nversion = \"1.2.0\"\nupdate = \"1h\"\n{more}"
    );
    let sample =
        "{ \"now\": \"2026-12-28T08:00:00Z\", \"time_zone\": \"Europe/Berlin\", \"data\": {} }";
    [
        ("plugin.toml", &*manifest),
        ("template.html", "<p>{{ title }}</p>"),
        ("locales/en.json", "{ \"name\": \"Rates\" }"),
        ("samples/day.json", sample),
        ("LICENSE", "MIT"),
        ("README.md", "Not one of its files"),
    ]
    .map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec()))
    .into()
}

fn below(folder: &str, files: Files) -> Files {
    let files = files.into_iter();
    files
        .map(|(path, content)| (format!("{folder}/{path}"), content))
        .collect()
}

/// The board of a test: what is installed, and what the list says.
struct Board {
    folder: PathBuf,
    hosts: Hosts,
    news: News,
    /// What comes of drawing a sample.
    drawn: Result<Option<Bytes>, Fault>,
    /// How often one was asked for.
    count: Cell<usize>,
}

const REPO: &str = "github.com/mila-example/inkberry-rates";
const MAIN: &[&str] = &["refs/heads/main"];

impl Board {
    fn new(test: &str) -> Board {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("others-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        Board {
            folder: folder.join("plugins"),
            hosts: Hosts::default(),
            news: News::default(),
            drawn: Ok(None),
            count: Cell::new(0),
        }
    }

    fn check(&self, wanted: Wanted) -> Result<Staged, Fault> {
        check(
            wanted,
            &Around {
                plugins: &self.folder,
                installed: &sources(&self.folder),
                news: &self.news,
                program: "0.3.0".parse().unwrap(),
                lang: "en",
                now: Now {
                    steady: Duration::ZERO,
                    wall: Some("2026-12-30T09:00:00Z".parse().unwrap()),
                },
                fetch: &self.hosts,
                draw: &|_| {
                    self.count.set(self.count.get() + 1);
                    self.drawn.clone()
                },
            },
        )
    }

    fn link(&self, link: &str) -> Result<Staged, Fault> {
        self.check(Wanted::Link(link.to_owned()))
    }

    fn file(&self, name: &str, content: &[u8]) -> Result<Staged, Fault> {
        let aside = Aside::new(&self.folder).unwrap();
        fs::write(aside.archive(), content).unwrap();
        let name = name.to_owned();
        self.check(Wanted::File { name, aside })
    }

    /// Like the keeper.
    fn install(&self, staged: &Staged) {
        for offer in &staged.offers {
            let id = &offer.plugin.as_ref().unwrap().manifest.id;
            swap_in(&self.folder, id, &offer.folder).unwrap();
        }
    }

    /// Installs what is behind a link.
    #[track_caller]
    fn have(&self, link: &str) {
        self.install(&self.link(link).unwrap());
    }

    /// Hidden names in the folder of the plugins: what has not been cleared away.
    fn left(&self) -> usize {
        let names = fs::read_dir(&self.folder).into_iter().flatten();
        let names = names.map(|its| its.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name.starts_with('.')).count()
    }
}

/// The fault of the only plugin.
#[track_caller]
fn refused(result: Result<Staged, Fault>) -> Fault {
    result.map(|_| "a plugin").expect_err("a fault")
}

fn entry(id: &str, place: Place, commit: &str, sha256: &str) -> Entry {
    Entry {
        id: id.to_owned(),
        category: Category::Other,
        place,
        commit: commit.to_owned(),
        sha256: sha256.to_owned(),
        version: "1.2.0".parse().unwrap(),
        author: "Mila Brandt".to_owned(),
        name: BTreeMap::new(),
        about: BTreeMap::new(),
        may: Rights::default(),
        key: None,
        picture: format!("{id}-1a2b3c4d.png"),
    }
}

fn hash_of(files: &Files) -> String {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let board = Board::new(&format!("hash-{}", LAST.fetch_add(1, Ordering::SeqCst)));
    let staged = board.file("rates.tar.gz", &tar(files)).unwrap();
    staged.offers[0].source.sha256.clone()
}

#[test]
fn a_link_becomes_a_staged_plugin() {
    let board = Board::new("link");
    let commit = board.hosts.push(REPO, MAIN, &plugin("rates", ""));
    let staged = board
        .link("https://github.com/mila-example/inkberry-rates")
        .unwrap();
    let [offer] = &staged.offers[..] else {
        panic!("{} plugins", staged.offers.len())
    };
    assert_eq!(offer.plugin.as_ref().unwrap().name("en"), "Rates");
    let expected = From::Link {
        place: place(Host::GitHub, "mila-example/inkberry-rates", ""),
        commit: commit.clone(),
    };
    assert_eq!(offer.source.from, expected);
    assert_eq!(offer.source.date, "2026-12-14".parse().ok());
    assert_eq!(
        (offer.source.sha256.len(), offer.source.listed),
        (64, false)
    );
    let kept = fs::read_to_string(offer.folder.join(".source.json")).unwrap();
    assert_eq!(serde_json::from_str::<Source>(&kept).unwrap(), offer.source);
    assert!(!offer.folder.join("README.md").exists());
    let aside = offer.folder.parent().unwrap().to_owned();
    assert!(!aside.join("archive").exists());
    let list = "github.com/mila-example/inkberry-rates.git/git-upload-pack".to_owned();
    let archive = format!("codeload.github.com/mila-example/inkberry-rates/tar.gz/{commit}");
    assert_eq!(board.hosts.asked(), [list, archive]);
    assert_eq!(board.count.get(), 1);
    drop(staged);
    assert!(!aside.exists());
}

#[test]
fn a_file_too() {
    let board = Board::new("file");
    let archive = tar(&below("inkberry-rates-main", plugin("rates", "")));
    let staged = board.file("rates.tar.gz", &archive).unwrap();
    let source = &staged.offers[0].source;
    let name = "rates.tar.gz".to_owned();
    assert_eq!(source.from, From::File { name: name.clone() });
    assert_eq!(source.sha256, hash_of(&plugin("rates", "")));
    assert!(board.hosts.asked().is_empty());
    for (content, expected) in [
        (tar(&vec![]), Fault::NoPluginInFile { name: name.clone() }),
        (
            b"<html>".to_vec(),
            Fault::NotAnArchive { name: name.clone() },
        ),
        (archive[..90].to_vec(), Fault::NotAnArchive { name }),
    ] {
        assert_eq!(refused(board.file("rates.tar.gz", &content)), expected);
    }
    drop(staged);
    assert_eq!(board.left(), 0);
}

#[test]
fn a_link_with_a_folder() {
    let board = Board::new("folder");
    let mut files = below("plugins/rates", plugin("rates", ""));
    files.extend(below("plugins/plants", plugin("plants", "")));
    for repo in [
        REPO,
        "gitlab.com/more/of/inkberry-rates",
        "codeberg.org/mila-example/rates",
    ] {
        board
            .hosts
            .push(repo, &["refs/heads/main", "refs/heads/feature/new"], &files);
        let page = match repo.split('/').next().unwrap() {
            "gitlab.com" => "-/tree",
            "codeberg.org" => "src/branch",
            _ => "tree",
        };
        let link = format!("https://{repo}/{page}/feature/new/plugins/rates");
        let staged = board.link(&link).unwrap();
        assert_eq!(staged.offers.len(), 1, "{link}");
        let From::Link { place, .. } = &staged.offers[0].source.from else {
            panic!("{link}")
        };
        assert_eq!(place.folder, "plugins/rates");
        assert_eq!(place.follow, Follow::Branch("feature/new".to_owned()));

        let all = board.link(&format!("https://{repo}")).unwrap();
        let folders = all.offers.iter().map(|offer| offer.source.from.to_string());
        let folders: Vec<_> = folders.collect();
        assert_eq!(
            folders,
            ["plants", "rates"].map(|its| format!("{repo}/plugins/{its}"))
        );
    }
    let nothing = board.link(&format!("https://{REPO}/tree/main/docs"));
    let host = "github.com".to_owned();
    assert_eq!(refused(nothing), Fault::NoPlugin { host });
    assert_eq!(board.left(), 0);
}

#[test]
fn a_release() {
    let board = Board::new("release");
    let old = board
        .hosts
        .push(REPO, &["refs/tags/v1"], &plugin("rates", ""));
    let new = board.hosts.push(
        REPO,
        &["refs/tags/v2"],
        &plugin("rates", "author = \"Mila\"\n"),
    );
    board.hosts.push(REPO, MAIN, &vec![]);
    for (link, follow, expected) in [
        ("releases/latest", Follow::Latest, &new),
        ("releases/tag/v1", Follow::Tag("v1".to_owned()), &old),
        (
            "archive/refs/tags/v2.zip",
            Follow::Tag("v2".to_owned()),
            &new,
        ),
    ] {
        let staged = board.link(&format!("https://{REPO}/{link}")).unwrap();
        let From::Link { place, commit } = &staged.offers[0].source.from else {
            panic!("{link}")
        };
        assert_eq!((&place.follow, commit), (&follow, expected), "{link}");
    }
}

#[test]
fn the_first_reason_is_the_most_useful() {
    let mut board = Board::new("reasons");
    let reason = |change: &dyn Fn(&mut Files), more: &str, id: &str| {
        let mut files = plugin(id, more);
        change(&mut files);
        board.hosts.push(REPO, MAIN, &files);
        refused(board.link(REPO))
    };
    let as_is = |_: &mut Files| {};
    let too_large = |files: &mut Files| {
        // Before the manifest, which is then not taken any more.
        files.insert(0, ("summary.txt".to_owned(), vec![b'x'; 5000]));
    };
    let newer = "inkberry = \"9.0.0\"\nfuture = true\n";
    let expected = Fault::Newer {
        name: "Rates".to_owned(),
        needs: "9.0.0".parse().ok(),
    };
    assert_eq!(reason(&as_is, newer, "rates"), expected);
    let Fault::Newer { needs, .. } = reason(&as_is, newer, "weather") else {
        panic!("its name is that of ours, but a newer program may not have ours")
    };
    assert_eq!(needs, "9.0.0".parse().ok());
    let id = "weather".to_owned();
    assert_eq!(
        reason(&as_is, "future = true\n", "weather"),
        Fault::BuiltIn { id }
    );
    let id = "home".to_owned();
    assert_eq!(reason(&as_is, "", "home"), Fault::BuiltIn { id });
    let author = Some(format!("https://{REPO}"));
    for (change, more, part) in [
        (
            &as_is as &dyn Fn(&mut Files),
            "future = true\n",
            "plugin.toml, ",
        ),
        (&too_large, "", "summary.txt: larger than 4 KB"),
        (
            &|files: &mut Files| files.retain(|(path, _)| !path.contains("template")),
            "",
            "template.html: ",
        ),
        (
            &|files: &mut Files| files.retain(|(path, _)| !path.contains("en.json")),
            "",
            "the plugin has no name",
        ),
    ] {
        let Fault::Mistake { text, author: its } = reason(change, more, "rates") else {
            panic!("no mistake: {part}")
        };
        assert!(text.starts_with(part), "{text}");
        assert_eq!(its, author);
    }
    board.news.list.withdrawn = vec![Withdrawn {
        place: Some(place(Host::GitHub, "mila-example/inkberry-rates", "")),
        sha256: None,
        why: Why::Harmful,
    }];
    assert_eq!(refused(board.link(REPO)), {
        // The mistake of the last one comes first.
        let text = "the plugin has no name in any language".to_owned();
        Fault::Mistake { text, author }
    });
}

#[test]
fn the_same_place_is_an_update() {
    let board = Board::new("update");
    board.hosts.push(
        REPO,
        &["refs/heads/main", "refs/tags/v1"],
        &plugin("rates", ""),
    );
    board.have(REPO);
    let more = "author = \"Mila\"\n";
    let commit = board.hosts.push(REPO, MAIN, &plugin("rates", more));
    let updates = [
        board.link("github.com/Mila-Example/Inkberry-Rates/tree/main"),
        board.link(&format!("{REPO}/releases/tag/v1")),
        board.check(Wanted::Newer("rates".to_owned())),
    ];
    for update in updates {
        assert_eq!(update.unwrap().offers.len(), 1);
    }
    board.hosts.asked();
    let update = board.check(Wanted::Newer("rates".to_owned())).unwrap();
    let From::Link { commit: its, place } = &update.offers[0].source.from else {
        panic!("a file")
    };
    assert_eq!((its, &place.follow), (&commit, &Follow::Head));
    // Another plugin below it is not meant.
    let mut files = plugin("rates", more);
    files.extend(below("examples/plants", plugin("plants", "")));
    board.hosts.push(REPO, MAIN, &files);
    assert_eq!(board.link(REPO).unwrap().offers.len(), 2);
    assert_eq!(
        board
            .check(Wanted::Newer("rates".to_owned()))
            .unwrap()
            .offers
            .len(),
        1
    );
    assert_eq!(
        refused(board.check(Wanted::Newer("gone".to_owned()))),
        Fault::Expired
    );
}

#[test]
fn only_a_link_against_another_link_is_refused() {
    const OTHER: &str = "codeberg.org/jo-example/rates";
    let file = |board: &Board| board.file("rates.zip", &tar(&plugin("rates", "")));
    let link = |board: &Board| board.link(REPO);
    let other = |board: &Board| board.link(OTHER);
    type Way<'a> = &'a dyn Fn(&Board) -> Result<Staged, Fault>;
    let ways: [(&str, Way); 3] = [(REPO, &link), (OTHER, &other), ("rates.zip", &file)];
    for (there, first) in ways {
        for (comes, second) in ways {
            let board = Board::new("against");
            for repo in [REPO, OTHER] {
                board.hosts.push(repo, MAIN, &plugin("rates", ""));
            }
            board.install(&first(&board).unwrap());
            let result = second(&board).map(|_| ());
            let expected = match [there, comes] {
                [REPO, OTHER] | [OTHER, REPO] => Err(Fault::Elsewhere {
                    id: "rates".to_owned(),
                    name: "Rates".to_owned(),
                    whence: there.to_owned(),
                }),
                _ => Ok(()),
            };
            assert_eq!(result, expected, "{there}, then {comes}");
            fs::remove_file(board.folder.join("rates/.source.json")).unwrap();
            assert!(second(&board).is_ok(), "a copy by hand, then {comes}");
        }
    }
}

#[test]
fn the_second_of_three_installs_too() {
    let board = Board::new("three");
    let ids = ["one", "three", "two"];
    let mut files: Files = ids
        .iter()
        .flat_map(|id| below(id, plugin(id, "")))
        .collect();
    files.extend(below("wrong", plugin("wrong", "future = true\n")));
    board.hosts.push(REPO, MAIN, &files);
    let staged = board.link(REPO).unwrap();
    assert_eq!(
        board.count.get(),
        0,
        "each is drawn when somebody looks at it"
    );
    let [one, three, two, wrong] = &staged.offers[..] else {
        panic!("{} plugins", staged.offers.len())
    };
    assert!(matches!(wrong.plugin, Err(Fault::Mistake { .. })));
    for (id, offer) in ids.iter().zip([one, three, two]) {
        assert!(offer.folder.exists(), "{id}");
        swap_in(&board.folder, id, &offer.folder).unwrap();
        assert!(!offer.folder.exists());
    }
    assert_eq!(sources(&board.folder).into_keys().collect::<Vec<_>>(), ids);
}

#[test]
fn a_sample_that_fails_never_replaces_a_plugin() {
    let mut board = Board::new("fails");
    board.hosts.push(REPO, MAIN, &plugin("rates", ""));
    board.have(REPO);
    let before = sources(&board.folder);
    let text = "template.html, line 1: no such filter".to_owned();
    for fault in [Fault::Mistake { text, author: None }, Fault::NotShut] {
        board.drawn = Err(fault.clone());
        assert_eq!(refused(board.link(REPO)), fault);
    }
    assert_eq!(sources(&board.folder), before);
    assert_eq!(board.left(), 0);
}

/// Of a panel in this language.
fn setup(lang: &str) -> Setup {
    let settings = Settings::parse(&format!("lang = \"{lang}\""), &[]).unwrap();
    let description = known()[0].clone();
    Setup {
        panel: description.panel(settings.rotation),
        plugins: BTreeMap::new(),
        settings,
    }
}

fn program(name: &str) -> PathBuf {
    match name {
        "" => env!("CARGO_BIN_EXE_inkberry").into(),
        name => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/programs")
            .join(name),
    }
}

#[test]
fn a_picture_is_drawn_once() {
    let board = Board::new("once");
    board.hosts.push(REPO, MAIN, &plugin("rates", ""));
    let staged = board.link(REPO).unwrap();
    let offer = &staged.offers[0];
    let first = draw(offer, &setup("de"), &[], &program(""))
        .unwrap()
        .unwrap();
    assert!(first.starts_with(b"\x89PNG"));
    let size: Vec<_> = first[16..24]
        .chunks(4)
        .map(|size| u32::from_be_bytes(size.try_into().unwrap()))
        .collect();
    assert_eq!(size, [800, 480]);
    // Nobody asks a program that is not there.
    let again = draw(offer, &setup("en"), &[], Path::new("/not/there")).unwrap();
    assert_eq!(again, Some(first));
}

#[test]
fn each_end_of_the_picture_has_its_fault() {
    let board = Board::new("ends");
    let end = |template: &str, program: &Path| {
        let mut files = plugin("rates", "homepage = \"https://example.com/rates\"\n");
        files[1].1 = template.as_bytes().to_vec();
        let staged = board.file("rates.zip", &tar(&files)).unwrap();
        draw(&staged.offers[0], &setup("en"), &[], program)
    };
    let Err(Fault::Mistake { text, author }) = end("<p>{{ now|nothing }}</p>", &program("")) else {
        panic!("a mistake in the template")
    };
    assert!(text.contains("template.html"), "{text}");
    assert_eq!(author.as_deref(), Some("https://example.com/rates"));
    let dead = end("<p>x</p>", &program("dies.sh"));
    assert!(matches!(dead, Err(Fault::NotDrawn(_))), "{dead:?}");
    let nobody = end("<p>x</p>", Path::new("/not/there"));
    assert!(matches!(nobody, Err(Fault::NotDrawn(_))), "{nobody:?}");
    assert_eq!(end("", &program("")), Ok(None), "it has nothing to show");
}

#[test]
fn a_plugin_without_a_sample_can_be_installed() {
    let board = Board::new("no-sample");
    let mut files = plugin("rates", "");
    files.retain(|(path, _)| !path.starts_with("samples"));
    board.hosts.push(REPO, MAIN, &files);
    let staged = board.link(REPO).unwrap();
    let picture = draw(
        &staged.offers[0],
        &setup("en"),
        &[],
        Path::new("/not/there"),
    );
    assert_eq!(picture, Ok(None));
}

#[test]
fn the_forty_first_is_too_many() {
    let board = Board::new("many");
    let put = |id: &str, photo: usize| {
        for (path, content) in plugin(id, "") {
            let path = board.folder.join(id).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fs::write(board.folder.join(id).join("LICENSE"), vec![b' '; photo]).unwrap();
    };
    for number in 0..39 {
        put(&format!("other-{number}"), 0);
    }
    board.hosts.push(REPO, MAIN, &plugin("rates", ""));
    board.have(REPO);
    assert_eq!(
        board.link(REPO).unwrap().offers.len(),
        1,
        "an update of the fortieth"
    );
    board.hosts.push(REPO, MAIN, &plugin("plants", ""));
    assert_eq!(refused(board.link(REPO)), Fault::Full);

    let board = Board::new("bytes");
    let large = |id: &str| {
        let mut files = plugin(id, "");
        for number in 0..3 {
            files.push((format!("themes/{number}.html"), vec![b' '; 256 << 10]));
        }
        files
    };
    for number in 0..10 {
        let repo = format!("{REPO}-{number}");
        board
            .hosts
            .push(&repo, MAIN, &large(&format!("large-{number}")));
        board.have(&repo);
    }
    board.hosts.push(REPO, MAIN, &large("rates"));
    assert_eq!(refused(board.link(REPO)), Fault::Full);
    let update = board.link(&format!("{REPO}-9"));
    assert_eq!(update.unwrap().offers.len(), 1);
}

#[test]
fn a_withdrawn_plugin_is_refused() {
    let own = place(Host::GitHub, "mila-example/inkberry-rates", "");
    let hash = hash_of(&plugin("rates", ""));
    let withdrawn = |place: Option<&Place>, hash: Option<&str>| {
        let mut board = Board::new("withdrawn");
        board.news.list.withdrawn = vec![Withdrawn {
            place: place.cloned(),
            sha256: hash.map(str::to_owned),
            why: Why::Broken,
        }];
        board
    };
    // By its hash, wherever it comes from.
    let board = withdrawn(None, Some(&hash));
    let from_file =
        |board: &Board, more: &str| board.file("rates.zip", &tar(&plugin("rates", more)));
    assert_eq!(
        refused(from_file(&board, "")),
        Fault::Withdrawn(Why::Broken)
    );
    assert!(from_file(&board, "author = \"Mila\"\n").is_ok());
    // Every commit of a place, under any name.
    for board in [
        withdrawn(Some(&own), None),
        withdrawn(Some(&own), Some("ab12")),
    ] {
        board
            .hosts
            .push(REPO, MAIN, &plugin("other", "author = \"Mila\"\n"));
        assert_eq!(refused(board.link(REPO)), Fault::Withdrawn(Why::Broken));
        assert!(from_file(&board, "").is_ok());
    }
    let board = withdrawn(Some(&own), Some(&hash));
    assert_eq!(
        refused(from_file(&board, "")),
        Fault::Withdrawn(Why::Broken)
    );
}

#[test]
fn an_entry_with_another_hash_differs() {
    let mut board = Board::new("differs");
    let folder = "examples/rates";
    let mut files = below(folder, plugin("rates", ""));
    files.extend(below("examples/rates/more", plugin("more", "")));
    let commit = board.hosts.push(REPO, MAIN, &files);
    // The author goes on, but the entry names a commit.
    board
        .hosts
        .push(REPO, MAIN, &plugin("rates", "author = \"Mila\"\n"));
    let own = place(Host::GitHub, "mila-example/inkberry-rates", folder);
    let hash = hash_of(&plugin("rates", ""));
    let listed = || Wanted::Listed("rates".to_owned());
    for (id, hash, commit, fault) in [
        ("rates", &*hash, &*commit, None),
        ("rates", "ab12", &commit, Some(Fault::Differs)),
        (
            "rates",
            &hash,
            &"0".repeat(40),
            Some(Fault::NoPage {
                host: "github.com".to_owned(),
            }),
        ),
        ("plants", &hash, &commit, Some(Fault::Expired)),
    ] {
        board.news.list.entries = vec![entry(id, own.clone(), commit, hash)];
        match (board.check(listed()), fault) {
            (Ok(staged), None) => assert!(staged.offers[0].source.listed),
            (result, Some(fault)) => assert_eq!(refused(result), fault),
            (Err(fault), None) => panic!("{fault:?}"),
        }
    }
}

#[test]
fn a_file_that_is_in_the_list_counts_as_looked_through() {
    let mut board = Board::new("listed");
    let files = plugin("rates", "");
    let old = place(Host::GitHub, "mila-example/inkberry-rates", "");
    let commit = board.hosts.push(REPO, MAIN, &files);
    board.news.list.entries = vec![entry("rates", old, &commit, &hash_of(&files))];
    let staged = board.file("rates.zip", &tar(&files)).unwrap();
    assert!(staged.offers[0].source.listed);
    board.install(&staged);

    // From now on it follows the list, also to another place.
    let new = plugin("rates", "author = \"Mila\"\n");
    const MOVED: &str = "codeberg.org/mila-example/rates";
    const COPY: &str = "github.com/jo-example/rates";
    let commit = board.hosts.push(MOVED, MAIN, &new);
    let moved = place(Host::Codeberg, "mila-example/rates", "");
    board.have(REPO);
    board.hosts.push(COPY, MAIN, &files);
    let copied = refused(board.link(COPY));
    assert!(matches!(copied, Fault::Elsewhere { .. }), "{copied:?}");
    board.news.list.entries = vec![entry("rates", moved, &commit, &hash_of(&new))];
    let staged = board.check(Wanted::Newer("rates".to_owned())).unwrap();
    assert_eq!(staged.offers[0].source.from.to_string(), MOVED);

    // One that nobody follows any more.
    let staged = board.file("rates.zip", &tar(&files)).unwrap();
    board.install(&staged);
    board.news.list = List::default();
    assert_eq!(
        refused(board.check(Wanted::Newer("rates".to_owned()))),
        Fault::Expired
    );
}

/// The list of 0.1.0 named folders in the repository of the program, the new one others.
#[test]
fn a_plugin_from_the_first_list_is_updated_by_the_new_one() {
    let mut board = Board::new("first-list");
    let (old, new) = (plugin("rates", ""), plugin("rates", "author = \"Mila\"\n"));
    let of = |repo: &str, folder: &str| place(Host::GitHub, repo, folder);
    for (repo, folder, files) in [
        ("example/inkberry", "examples/rates", &old),
        ("example/inkberry-plugins", "plugins/rates", &new),
    ] {
        let files = below(folder, files.clone());
        let commit = board
            .hosts
            .push(&format!("github.com/{repo}"), MAIN, &files);
        let hash = hash_of(&files);
        board.news.list.entries = vec![entry("rates", of(repo, folder), &commit, &hash)];
        let wanted = match repo {
            "example/inkberry" => Wanted::Listed("rates".to_owned()),
            _ => Wanted::Newer("rates".to_owned()),
        };
        let staged = board.check(wanted).unwrap();
        assert!(staged.offers[0].source.listed);
        let from = staged.offers[0].source.from.to_string();
        assert_eq!(from, format!("github.com/{repo}/{folder}"));
        board.install(&staged);
    }
}

#[test]
fn an_archive_can_have_too_much() {
    let board = Board::new("much");
    let many = (0..21).flat_map(|number| below(&number.to_string(), plugin("rates", "")));
    board.hosts.push(REPO, MAIN, &many.collect());
    assert_eq!(refused(board.link(REPO)), Fault::TooMany { most: 20 });
    let mut files = plugin("rates", "");
    files.push(("film".to_owned(), vec![0; 101 << 20]));
    board.hosts.push(REPO, MAIN, &files);
    let expected = Fault::TooLarge {
        name: "inkberry-rates".to_owned(),
        most: 100 << 20,
    };
    assert_eq!(refused(board.link(REPO)), expected);
    assert_eq!(board.left(), 0);
}
