//! Asks a host for commits and their files, without git and without an account.
//!
//! The commit comes from git's own protocol, version 2, which is the same on all hosts:
//! <https://git-scm.com/docs/protocol-v2>. The files come as the archive that each host makes.

use std::fs::File;
use std::io::{self, Write};
use std::slice;
use std::time::Instant;

use jiff::Timestamp;

use super::archive::LARGEST_PACKED;
use super::link::{self, Kind, Part, Pasted, is_commit};
use super::{Fault, Follow, Host, Place, Repo};
use crate::fetch::{Download, ErrorKind, Fetch, FetchError, Site, escape_all};

/// Of a single file, in bytes.
const LARGEST_FILE: u64 = 256 << 10;
/// Of a list of branches and tags.
const LARGEST_LIST: u64 = 1 << 20;
/// How often a repository may have changed its name.
const MOST_NAMES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    /// Like "refs/heads/main".
    pub name: String,
    /// For an annotated tag the one behind it.
    pub commit: String,
}

/// The place that was pasted, and its commit now.
pub fn find(pasted: &Pasted, fetch: &dyn Fetch, end: Instant) -> Result<(Place, String), Fault> {
    let repo = pasted.repo.clone();
    let follow = match &pasted.part {
        Part::Whole => Follow::Head,
        Part::Latest => Follow::Latest,
        Part::Tag(tag) => Follow::Tag(tag.clone()),
        Part::Tree { rest, kind } => return in_tree(repo, rest, *kind, fetch, end),
    };
    let folder = String::new();
    let place = Place {
        repo,
        follow,
        folder,
    };
    let commit = commit(&place, fetch, end)?;
    Ok((place, commit))
}

/// The name of a branch can have a `/`, so the longest name that fits wins and the rest is a folder.
fn in_tree(
    repo: Repo,
    rest: &str,
    kind: Option<Kind>,
    fetch: &dyn Fetch,
    end: Instant,
) -> Result<(Place, String), Fault> {
    let kinds = kind.map_or(vec![Kind::Branch, Kind::Tag], |kind| vec![kind]);
    let first = rest.split('/').next().unwrap_or_default();
    let prefixes = kinds.iter().map(|kind| format!("{}{first}", kind.prefix()));
    let refs = refs(&repo, &prefixes.collect::<Vec<_>>(), fetch, end)?;
    let fitting = refs.iter().filter_map(|known| {
        let mut kinds = kinds.iter();
        let (kind, name) =
            kinds.find_map(|kind| Some((*kind, known.name.strip_prefix(kind.prefix())?)))?;
        let folder = rest.strip_prefix(name)?;
        let folder = match folder {
            "" => "",
            _ => folder.strip_prefix('/')?,
        };
        Some((kind, name, folder, &known.commit))
    });
    // Of a branch and a tag with one name the branch, because it goes on.
    let best = fitting.max_by_key(|(kind, name, ..)| (name.len(), *kind == Kind::Branch));
    let (kind, name, folder, commit) = best.ok_or_else(|| nothing_at(&repo))?;
    let follow = match kind {
        Kind::Branch => Follow::Branch(name.to_owned()),
        Kind::Tag => Follow::Tag(name.to_owned()),
    };
    let folder = folder.to_owned();
    let commit = commit.clone();
    let place = Place {
        repo,
        follow,
        folder,
    };
    Ok((place, commit))
}

/// The commit that a place leads to now.
pub fn commit(place: &Place, fetch: &dyn Fetch, end: Instant) -> Result<String, Fault> {
    let name = match &place.follow {
        Follow::Head => "HEAD".to_owned(),
        Follow::Branch(branch) => format!("{}{branch}", Kind::Branch.prefix()),
        Follow::Tag(tag) => format!("{}{tag}", Kind::Tag.prefix()),
        Follow::Latest => {
            let tag = latest(&place.repo, fetch, end)?;
            format!("{}{tag}", Kind::Tag.prefix())
        }
    };
    let refs = refs(&place.repo, slice::from_ref(&name), fetch, end)?;
    let known = refs.into_iter().find(|known| known.name == name);
    known
        .map(|known| known.commit)
        .ok_or_else(|| nothing_at(&place.repo))
}

/// The tag of the latest release. Only GitHub has a page for it, which redirects to that of the tag.
fn latest(repo: &Repo, fetch: &dyn Fetch, end: Instant) -> Result<String, Fault> {
    let mut repo = repo.clone();
    for _ in 0..MOST_NAMES {
        let host = repo.host.name();
        let url = format!("https://{host}/{}/releases/latest", repo.path);
        let sites = [site(host)];
        let page = Download {
            follow: false,
            ..plain(&url, &sites, LARGEST_FILE, end)
        };
        let received = fetch.download(&page, &mut io::sink());
        let received = received.map_err(|error| fault(&repo, error))?;
        let to = received.leads_to.and_then(|url| link::read(&url).ok());
        let Some(to) = to.filter(|to| to.repo.host == repo.host) else {
            break;
        };
        match to.part {
            Part::Tag(tag) => return Ok(tag),
            Part::Latest if to.repo != repo => repo = to.repo, // it has another name now
            _ => break,
        }
    }
    Err(nothing_at(&repo))
}

/// The branches and tags whose names begin with one of `prefixes`.
fn refs(
    repo: &Repo,
    prefixes: &[String],
    fetch: &dyn Fetch,
    end: Instant,
) -> Result<Vec<Ref>, Fault> {
    let host = repo.host.name();
    let url = format!("https://{host}/{}.git/git-upload-pack", repo.path);
    let mut body = packet("command=ls-refs\n") + "0001" + &packet("peel\n");
    for prefix in prefixes {
        body += &packet(&format!("ref-prefix {prefix}\n"));
    }
    body += "0000";
    let sites = [site(host)];
    let asked = Download {
        body: Some(body.as_bytes()),
        headers: &[
            ("Git-Protocol", "version=2"),
            ("Content-Type", "application/x-git-upload-pack-request"),
        ],
        ..plain(&url, &sites, LARGEST_LIST, end)
    };
    let mut answer = Vec::new();
    let done = fetch.download(&asked, &mut answer);
    done.map_err(|error| fault(repo, error))?;
    read_refs(&answer).map_err(|_| Fault::NotWhole)
}

/// The `.tar.gz` of a commit. From GitLab it has only the folder of the place.
pub fn archive(
    place: &Place,
    commit: &str,
    fetch: &dyn Fetch,
    end: Instant,
    into: &mut File,
) -> Result<(), Fault> {
    let path = &place.repo.path;
    let name = path.rsplit('/').next().unwrap_or_default();
    let (host, file) = match place.repo.host {
        Host::GitHub => ("codeload.github.com", format!("{path}/tar.gz/{commit}")),
        Host::GitLab => {
            let folder = match place.folder.as_str() {
                "" => String::new(),
                folder => format!("?path={}", escape_all(folder)),
            };
            let file = format!("{path}/-/archive/{commit}/{name}-{commit}.tar.gz{folder}");
            ("gitlab.com", file)
        }
        Host::Codeberg => ("codeberg.org", format!("{path}/archive/{commit}.tar.gz")),
    };
    let url = format!("https://{host}/{file}");
    let sites = [site(host)];
    let mut card = Card {
        file: into,
        is_full: false,
    };
    let asked = plain(&url, &sites, LARGEST_PACKED, end);
    let done = fetch.download(&asked, &mut card);
    done.map_err(|error| match error.kind {
        ErrorKind::TooLarge => Fault::TooLarge {
            name: name.to_owned(),
            most: LARGEST_PACKED,
        },
        ErrorKind::NotSaved if card.is_full => Fault::CardFull,
        _ => fault(&place.repo, error),
    })?;
    Ok(())
}

/// Remembers why a file could not be written.
struct Card<'a> {
    file: &'a mut File,
    is_full: bool,
}

impl Write for Card<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes);
        written.inspect_err(|error| self.is_full = error.kind() == io::ErrorKind::StorageFull)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// One small file of a commit, in the folder of the place.
pub fn file(
    place: &Place,
    commit: &str,
    name: &str,
    fetch: &dyn Fetch,
    end: Instant,
) -> Result<Vec<u8>, Fault> {
    let path = &place.repo.path;
    let parts = place.folder.split('/').filter(|part| !part.is_empty());
    let file: Vec<_> = parts.chain([name]).map(escape_all).collect();
    let file = file.join("/");
    let (host, file) = match place.repo.host {
        Host::GitHub => (
            "raw.githubusercontent.com",
            format!("{path}/{commit}/{file}"),
        ),
        Host::GitLab => ("gitlab.com", format!("{path}/-/raw/{commit}/{file}")),
        Host::Codeberg => ("codeberg.org", format!("{path}/raw/commit/{commit}/{file}")),
    };
    let url = format!("https://{host}/{file}");
    let sites = [site(host)];
    let mut content = Vec::new();
    let done = fetch.download(&plain(&url, &sites, LARGEST_FILE, end), &mut content);
    done.map_err(|error| match error.kind {
        ErrorKind::TooLarge => Fault::Mistake {
            text: format!("{name}: larger than {} KB", LARGEST_FILE >> 10),
            author: None,
        },
        _ => fault(&place.repo, error),
    })?;
    Ok(content)
}

pub(super) fn site(host: &str) -> Site {
    Site {
        https: true,
        host: host.to_owned(),
        port: 443,
    }
}

pub(super) fn plain<'a>(
    url: &'a str,
    sites: &'a [Site],
    largest: u64,
    end: Instant,
) -> Download<'a> {
    Download {
        url,
        sites,
        body: None,
        headers: &[],
        follow: true,
        largest,
        end,
    }
}

/// What people hear. A private repository answers like one that is not there.
fn fault(repo: &Repo, error: FetchError) -> Fault {
    let host = repo.host.name().to_owned();
    match error.kind {
        ErrorKind::Status(401 | 404 | 410) => Fault::NoPage { host },
        ErrorKind::Status(403 | 429) => {
            let pause = error.retry_after;
            let until = pause.and_then(|pause| Timestamp::now().checked_add(pause).ok());
            Fault::Pause { host, until }
        }
        ErrorKind::BeforeTheEnd | ErrorKind::TooLarge => Fault::NotWhole,
        ErrorKind::TooSlow => Fault::TooSlow,
        ErrorKind::NotSaved => Fault::Failed(error.text),
        ErrorKind::NoAnswer if error.is_unreachable => Fault::NoNetwork,
        _ => Fault::NoAnswer { host },
    }
}

fn nothing_at(repo: &Repo) -> Fault {
    let host = repo.host.name().to_owned();
    Fault::NoPage { host }
}

/// A line of the protocol: its length with these four digits, then the text.
fn packet(line: &str) -> String {
    format!("{:04x}{line}", line.len() + 4)
}

/// Reads an answer to `ls-refs`.
pub fn read_refs(answer: &[u8]) -> Result<Vec<Ref>, String> {
    let mut refs = Vec::new();
    let mut rest = answer;
    loop {
        let cut = || format!("the answer ends after {} names", refs.len());
        let (length, after) = rest.split_at_checked(4).ok_or_else(cut)?;
        let digits = length.iter().map(|digit| char::from(*digit).to_digit(16));
        let length = digits.reduce(|sum, digit| Some(sum? * 16 + digit?));
        let length = length.flatten().ok_or("a line without a length")?;
        if length == 0 {
            return Ok(refs);
        }
        let length = (length as usize).checked_sub(4);
        let length = length.ok_or("a line with a wrong length")?;
        let (line, after) = after.split_at_checked(length).ok_or_else(cut)?;
        refs.push(read_ref(&String::from_utf8_lossy(line)).ok_or("a line that names no commit")?);
        rest = after;
    }
}

/// Like "COMMIT refs/tags/v1 peeled:COMMIT".
fn read_ref(line: &str) -> Option<Ref> {
    let mut words = line.trim_end().split(' ');
    let (commit, name) = (words.next()?, words.next()?);
    let behind = words.find_map(|word| word.strip_prefix("peeled:"));
    let commit = behind.unwrap_or(commit);
    is_commit(commit).then(|| Ref {
        name: name.to_owned(),
        commit: commit.to_owned(),
    })
}
