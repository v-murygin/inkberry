//! Commits and their files, from a server on this computer that plays the hosts.

#[path = "common/server.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod server;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use inkberry::fetch::{
    Download, ErrorKind, Fetch, FetchError, FetchRequest, Live, Reach, Received, Site,
};
use inkberry::others::git::{Ref, archive, commit, file, find, read_refs};
use inkberry::others::link::read;
use inkberry::others::{Fault, Follow, Host, Place, Repo};
use jiff::Timestamp;
use server::{Server, redirect, reply, serve};

const LIMIT: Duration = Duration::from_secs(10);
/// That of `main`, unless a test says something else.
const MAIN: &str = "1111111111111111111111111111111111111111";
const OTHER: &str = "2222222222222222222222222222222222222222";
const TAG: &str = "3333333333333333333333333333333333333333";

/// Asks the server of a test instead of the internet.
struct Hosts {
    server: Server,
    /// The heads of all requests, with their bodies.
    asked: Arc<Mutex<Vec<String>>>,
}

impl Hosts {
    /// `answer` gets an address without its `https://`, and what was asked.
    fn new(answer: impl Fn(&str, &str) -> Vec<u8> + Send + 'static) -> Hosts {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        let server = serve(move |path, head| {
            log.lock().unwrap().push(head.to_owned());
            answer(&path[1..], head)
        });
        Hosts { server, asked }
    }

    /// All repositories have these branches and tags. A tag with a second commit is an annotated one.
    fn with(refs: &'static [(&str, &str, Option<&str>)]) -> Hosts {
        Hosts::new(move |address, head| {
            assert!(address.ends_with(".git/git-upload-pack"), "{address}");
            packets("200 OK", &list(refs, head))
        })
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Fetch for Hosts {
    fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        panic!("only downloads have the limits for this")
    }

    fn download(&self, asked: &Download, into: &mut dyn Write) -> Result<Received, FetchError> {
        let address = asked.url.strip_prefix("https://").unwrap();
        assert_eq!(asked.sites, [Site::of(asked.url).unwrap()]);
        let url = format!("{}/{address}", self.server.url);
        let sites = [Site::of(&url).unwrap()];
        let asked = Download {
            url: &url,
            sites: &sites,
            ..*asked
        };
        Live::new(Reach::ThisComputerToo, LIMIT).download(&asked, into)
    }
}

/// What a host answers to `ls-refs`: those that begin as the question says.
fn list(refs: &[(&str, &str, Option<&str>)], head: &str) -> String {
    let (_, question) = head.split_once("\n\n").unwrap();
    assert!(question.starts_with("0014command=ls-refs\n0001"));
    assert!(question.ends_with("0000"));
    let prefixes: Vec<_> = question
        .lines()
        .filter_map(|line| Some(line.split_once("ref-prefix ")?.1))
        .collect();
    assert!(!prefixes.is_empty());
    let mut answer = String::new();
    for (name, commit, behind) in refs {
        if prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            let peeled = behind.map(|commit| format!(" peeled:{commit}"));
            let line = format!("{commit} {name}{}\n", peeled.unwrap_or_default());
            answer.push_str(&packet(&line));
        }
    }
    answer + "0000"
}

fn packet(line: &str) -> String {
    format!("{:04x}{line}", line.len() + 4)
}

fn packets(status: &str, content: &str) -> Vec<u8> {
    let kind = "application/x-git-upload-pack-result";
    reply(&format!("{status}\r\nContent-Type: {kind}"), content)
}

fn end() -> Instant {
    Instant::now() + LIMIT
}

fn place(host: Host, path: &str, follow: Follow, folder: &str) -> Place {
    let (path, folder) = (path.to_owned(), folder.to_owned());
    Place {
        repo: Repo { host, path },
        follow,
        folder,
    }
}

/// The place and the commit of a link.
fn found(link: &str, hosts: &Hosts) -> Result<(Place, String), Fault> {
    find(&read(link).unwrap(), hosts, end())
}

fn nothing_at(host: &str) -> Fault {
    let host = host.to_owned();
    Fault::NoPage { host }
}

#[test]
fn the_default_branch_has_its_commit() {
    let hosts = Hosts::with(&[("HEAD", MAIN, None), ("refs/heads/main", MAIN, None)]);
    for (link, host, path) in [
        ("github.com/o/r", Host::GitHub, "o/r"),
        ("gitlab.com/g/more/p", Host::GitLab, "g/more/p"),
        ("codeberg.org/o/r", Host::Codeberg, "o/r"),
    ] {
        let own = place(host, path, Follow::Head, "");
        assert_eq!(found(link, &hosts), Ok((own.clone(), MAIN.to_owned())));
        assert_eq!(commit(&own, &hosts, end()), Ok(MAIN.to_owned()));
        let asked = hosts.asked().pop().unwrap();
        let address = format!("POST /{}/{path}.git/git-upload-pack ", host.name());
        assert!(asked.starts_with(&address), "{asked}");
        let asked = asked.to_lowercase();
        assert!(asked.contains("git-protocol: version=2"), "{asked}");
        let kind = "content-type: application/x-git-upload-pack-request";
        assert!(asked.contains(kind), "{asked}");
    }
}

#[test]
fn an_annotated_tag_gives_the_commit_behind_it() {
    let hosts = Hosts::with(&[
        ("refs/tags/v1", TAG, Some(MAIN)),
        ("refs/tags/v1.1", OTHER, None),
    ]);
    for (link, name, expected) in [
        ("github.com/o/r/releases/tag/v1", "v1", MAIN),
        ("github.com/o/r/releases/tag/v1.1", "v1.1", OTHER),
        ("codeberg.org/o/r/src/tag/v1", "v1", MAIN),
        ("github.com/o/r/tree/v1.1", "v1.1", OTHER),
    ] {
        let (place, commit) = found(link, &hosts).unwrap();
        assert_eq!(place.follow, Follow::Tag(name.to_owned()), "{link}");
        assert_eq!(commit, expected, "{link}");
    }
    let missing = found("github.com/o/r/releases/tag/v", &hosts);
    assert_eq!(missing, Err(nothing_at("github.com")));
}

#[test]
fn the_longest_branch_wins() {
    let hosts = Hosts::with(&[
        ("refs/heads/feature", MAIN, None),
        ("refs/heads/feature/rates", OTHER, None),
        ("refs/heads/feature/rates-2", TAG, None),
        ("refs/heads/both", MAIN, None),
        ("refs/tags/both", OTHER, None),
    ]);
    for (rest, branch, folder, expected) in [
        ("feature/rates/plugin", "feature/rates", "plugin", OTHER),
        ("feature/rates", "feature/rates", "", OTHER),
        ("feature/rate/a/b", "feature", "rate/a/b", MAIN),
        ("feature", "feature", "", MAIN),
        // The branch can bring new versions.
        ("both/plugin", "both", "plugin", MAIN),
    ] {
        let link = format!("github.com/o/r/tree/{rest}");
        let branch = Follow::Branch(branch.to_owned());
        let place = place(Host::GitHub, "o/r", branch, folder);
        assert_eq!(found(&link, &hosts), Ok((place, expected.to_owned())));
    }
    for rest in ["featur", "features", "main/feature"] {
        let link = format!("github.com/o/r/tree/{rest}");
        assert_eq!(
            found(&link, &hosts),
            Err(nothing_at("github.com")),
            "{rest}"
        );
    }
}

#[test]
fn a_branch_is_asked_by_prefix_only() {
    let hosts = Hosts::with(&[("refs/heads/main", MAIN, None)]);
    let asked = |link: &str| {
        found(link, &hosts).unwrap();
        let asked = hosts.asked().pop().unwrap();
        let prefixes = asked
            .lines()
            .filter_map(|line| Some(line.split_once("ref-prefix ")?.1.to_owned()));
        prefixes.collect::<Vec<_>>()
    };
    let branch = asked("codeberg.org/o/r/src/branch/main/rates");
    assert_eq!(branch, ["refs/heads/main"]);
    let either = asked("github.com/o/r/tree/main/rates");
    assert_eq!(either, ["refs/heads/main", "refs/tags/main"]);
}

#[test]
fn an_answer_can_be_damaged() {
    let main = packet(&format!("{MAIN} refs/heads/main\n"));
    let tag = packet(&format!("{TAG} refs/tags/v1 peeled:{OTHER}\n"));
    let refs = read_refs(format!("{main}{tag}0000").as_bytes()).unwrap();
    let known = |name: &str, commit: &str| Ref {
        name: name.to_owned(),
        commit: commit.to_owned(),
    };
    let expected = [known("refs/heads/main", MAIN), known("refs/tags/v1", OTHER)];
    assert_eq!(refs, expected);
    assert_eq!(read_refs(b"0000"), Ok(Vec::new()));

    for damaged in [
        "".to_owned(),
        main.clone(),
        format!("{main}00"),
        format!("{main}0001"),
        format!("{main}0003"),
        format!("{main}+004"),
        format!("{main}ffff{tag}0000"),
        format!("{main}zzzz{tag}0000"),
        format!("{main}é00"),
        format!("{}0000", packet("ERR no such repository\n")),
        format!("{}0000", packet("1234 refs/heads/main\n")),
        format!("{}0000", packet(MAIN)),
        format!(
            "{}0000",
            packet(&format!("{TAG} refs/tags/v1 peeled:../x\n"))
        ),
        "<!doctype html><title>Sign in</title>".to_owned(),
    ] {
        assert!(read_refs(damaged.as_bytes()).is_err(), "{damaged}");
        let hosts = Hosts::new(move |_, _| packets("200 OK", &damaged));
        assert_eq!(found("github.com/o/r", &hosts), Err(Fault::NotWhole));
    }

    // Too much is not read to its end.
    let line = packet(&format!("{MAIN} refs/heads/{}\n", "a".repeat(960)));
    let most = (1 << 20) - 4 - packet(&format!("{MAIN} HEAD\n")).len();
    let mut full = line.repeat(most / line.len());
    let rest = most - full.len();
    full += &packet(&format!("{MAIN} {}\n", "a".repeat(rest - 46)));
    full += &packet(&format!("{MAIN} HEAD\n"));
    full += "0000";
    assert_eq!(full.len(), 1 << 20);
    let one_more = format!("{full}0");
    let hosts = Hosts::new(move |_, _| packets("200 OK", &full));
    assert!(found("github.com/o/r", &hosts).is_ok());
    let hosts = Hosts::new(move |_, _| packets("200 OK", &one_more));
    assert_eq!(found("github.com/o/r", &hosts), Err(Fault::NotWhole));
}

#[test]
fn missing_and_private_are_one() {
    let host = "codeberg.org".to_owned();
    let silent = Fault::NoAnswer { host: host.clone() };
    for (status, expected) in [
        ("401 Unauthorized", nothing_at(&host)),
        ("404 Not Found", nothing_at(&host)),
        ("500 Internal Server Error", silent.clone()),
        ("503 Service Unavailable\r\nRetry-After: 60", silent),
        ("403 Forbidden", Fault::Pause { host, until: None }),
    ] {
        let hosts = Hosts::new(move |_, _| reply(status, "Repository not found."));
        let own = place(Host::Codeberg, "o/r", Follow::Head, "");
        assert_eq!(found("codeberg.org/o/r", &hosts), Err(expected.clone()));
        let got = file(&own, MAIN, "plugin.toml", &hosts, end());
        assert_eq!(got, Err(expected), "{status}");
    }
    for status in ["403 Forbidden", "429 Too Many Requests"] {
        let hosts = Hosts::new(move |_, _| reply(&format!("{status}\r\nRetry-After: 3600"), ""));
        let before = Timestamp::now();
        let Err(Fault::Pause { host, until }) = found("github.com/o/r", &hosts) else {
            panic!("{status}")
        };
        assert_eq!(host, "github.com");
        let pause = until.unwrap().duration_since(before).as_secs();
        assert!((3600..3660).contains(&pause), "{pause}");
    }
}

/// Fails with this before anything arrives.
struct Broken(FetchError);

impl Fetch for Broken {
    fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        Err(self.0.clone())
    }

    fn download(&self, _: &Download, _: &mut dyn Write) -> Result<Received, FetchError> {
        Err(self.0.clone())
    }
}

#[test]
fn what_went_wrong_on_the_way_has_a_reason() {
    let host = "github.com".to_owned();
    let silent = Fault::NoAnswer { host };
    let own = place(Host::GitHub, "o/r", Follow::Head, "");
    for (kind, expected) in [
        (ErrorKind::NoAnswer, silent.clone()),
        (ErrorKind::OtherSite, silent),
        (ErrorKind::TooSlow, Fault::TooSlow),
        (ErrorKind::BeforeTheEnd, Fault::NotWhole),
    ] {
        let broken = Broken(FetchError::new(kind, "it failed"));
        assert_eq!(commit(&own, &broken, end()), Err(expected), "{kind:?}");
    }
    let offline = Broken(FetchError {
        is_unreachable: true,
        ..FetchError::new(ErrorKind::NoAnswer, "not found")
    });
    assert_eq!(commit(&own, &offline, end()), Err(Fault::NoNetwork));
}

#[test]
fn the_latest_release_is_read_from_the_redirect() {
    const REFS: &[(&str, &str, Option<&str>)] = &[
        ("refs/tags/v2", OTHER, None),
        ("refs/tags/rates/v2", TAG, None),
    ];
    let leading = |to: &'static str| {
        Hosts::new(move |address, head| match address {
            "github.com/o/r/releases/latest" => redirect(to),
            // It has another name now.
            "github.com/o/new/releases/latest" => {
                redirect("https://github.com/o/new/releases/tag/v2")
            }
            "github.com/o/r.git/git-upload-pack" => packets("200 OK", &list(REFS, head)),
            _ => panic!("{address}"),
        })
    };
    let latest = place(Host::GitHub, "o/r", Follow::Latest, "");
    for (to, expected) in [
        ("https://github.com/o/r/releases/tag/v2", OTHER),
        ("https://github.com/o/r/releases/tag/rates%2Fv2", TAG),
        ("https://github.com/o/new/releases/latest", OTHER),
    ] {
        let hosts = leading(to);
        let expected = expected.to_owned();
        assert_eq!(
            found("github.com/o/r/releases", &hosts),
            Ok((latest.clone(), expected.clone()))
        );
        assert_eq!(commit(&latest, &hosts, end()), Ok(expected), "{to}");
    }
    for wrong in [
        "https://github.com/o/r/releases", // it has none
        "https://github.com/o/r/releases/latest",
        "https://github.com/login",
        "https://codeberg.org/o/r/releases/tag/v2",
        "https://example.org/o/r/releases/tag/v2",
        "https://github.com/o/r/releases/tag/v3",
    ] {
        let found = found("github.com/o/r/releases/latest", &leading(wrong));
        assert_eq!(found, Err(nothing_at("github.com")), "{wrong}");
    }
    let none = Hosts::new(|_, _| reply("200 OK", "a page"));
    let found = found("github.com/o/r/releases/latest", &none);
    assert_eq!(found, Err(nothing_at("github.com")));
}

/// What `archive` writes, and what it asks.
fn archived(place: &Place, hosts: &Hosts, test: &str) -> (Result<(), Fault>, Vec<u8>) {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("git-{test}"));
    let done = archive(place, MAIN, hosts, end(), &mut File::create(&path).unwrap());
    let written = fs::read(&path).unwrap();
    fs::remove_file(path).unwrap();
    (done, written)
}

fn first_line(hosts: &Hosts) -> String {
    let asked = hosts.asked().pop().unwrap();
    asked.lines().next().unwrap().to_owned()
}

#[test]
fn only_the_folder_comes_from_gitlab() {
    let hosts = Hosts::new(|_, _| reply("200 OK\r\nContent-Type: application/gzip", "packed"));
    for (host, path, folder, address) in [
        (
            Host::GitHub,
            "o/r",
            "a b",
            format!("codeload.github.com/o/r/tar.gz/{MAIN}"),
        ),
        (
            Host::Codeberg,
            "o/r",
            "a b",
            format!("codeberg.org/o/r/archive/{MAIN}.tar.gz"),
        ),
        (
            Host::GitLab,
            "g/more/p",
            "",
            format!("gitlab.com/g/more/p/-/archive/{MAIN}/p-{MAIN}.tar.gz"),
        ),
        (
            Host::GitLab,
            "g/p",
            "frames/a b&c",
            format!("gitlab.com/g/p/-/archive/{MAIN}/p-{MAIN}.tar.gz?path=frames%2Fa%20b%26c"),
        ),
    ] {
        let place = place(host, path, Follow::Head, folder);
        let done = archived(&place, &hosts, "folder");
        assert_eq!(done, (Ok(()), b"packed".to_vec()));
        assert_eq!(first_line(&hosts), format!("GET /{address} HTTP/1.1"));
    }
}

#[test]
fn an_archive_has_a_largest_size() {
    let hosts = Hosts::new(|_, _| reply("200 OK", &"x".repeat((20 << 20) + 1)));
    let own = place(Host::GitHub, "mila-example/rates", Follow::Head, "");
    let (done, written) = archived(&own, &hosts, "large");
    let name = "rates".to_owned();
    let most = 20 << 20;
    assert_eq!(done, Err(Fault::TooLarge { name, most }));
    assert!(written.len() as u64 <= most);
}

#[test]
fn a_file_that_cannot_be_written_is_not_the_fault_of_the_host() {
    let hosts = Hosts::new(|_, _| reply("200 OK", "packed"));
    let own = place(Host::GitHub, "o/r", Follow::Head, "");
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("git-closed");
    fs::write(&path, "").unwrap();
    let done = archive(&own, MAIN, &hosts, end(), &mut File::open(&path).unwrap());
    fs::remove_file(path).unwrap();
    assert!(matches!(done, Err(Fault::Failed(_))), "{done:?}");
    assert_eq!(hosts.asked().len(), 1);
    if cfg!(target_os = "linux") {
        let mut full = File::options().write(true).open("/dev/full").unwrap();
        let done = archive(&own, MAIN, &hosts, end(), &mut full);
        assert_eq!(done, Err(Fault::CardFull));
    }
}

#[test]
fn one_file_of_a_commit_can_be_asked() {
    let hosts = Hosts::new(|_, _| reply("200 OK\r\nContent-Type: text/html", "id = 1"));
    for (host, path, folder, address) in [
        (
            Host::GitHub,
            "o/r",
            "",
            format!("raw.githubusercontent.com/o/r/{MAIN}/plugin.toml"),
        ),
        (
            Host::GitHub,
            "o/r",
            "frames/ü?",
            format!("raw.githubusercontent.com/o/r/{MAIN}/frames/%C3%BC%3F/plugin.toml"),
        ),
        (
            Host::GitLab,
            "g/more/p",
            "a",
            format!("gitlab.com/g/more/p/-/raw/{MAIN}/a/plugin.toml"),
        ),
        (
            Host::Codeberg,
            "o/r",
            "",
            format!("codeberg.org/o/r/raw/commit/{MAIN}/plugin.toml"),
        ),
    ] {
        let place = place(host, path, Follow::Head, folder);
        let got = file(&place, MAIN, "plugin.toml", &hosts, end());
        assert_eq!(got, Ok(b"id = 1".to_vec()));
        assert_eq!(first_line(&hosts), format!("GET /{address} HTTP/1.1"));
    }
    let hosts = Hosts::new(|_, _| reply("200 OK", &"x".repeat((256 << 10) + 1)));
    let own = place(Host::GitHub, "o/r", Follow::Head, "");
    let got = file(&own, MAIN, "plugin.toml", &hosts, end());
    let Err(Fault::Mistake { text, author: None }) = got else {
        panic!("{got:?}")
    };
    assert!(text.contains("plugin.toml"), "{text}");
}
