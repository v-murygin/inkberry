//! What a pasted link means. Nothing here asks the network.

use super::{Fault, Host, Repo};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pasted {
    pub repo: Repo,
    pub part: Part,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Whole,
    Latest,
    Tag(String),
    /// A branch or a tag and perhaps a folder, not told apart yet.
    Tree {
        rest: String,
        kind: Option<Kind>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Branch,
    Tag,
}

impl Kind {
    /// What stands before its names in the list of a repository.
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Branch => "refs/heads/",
            Kind::Tag => "refs/tags/",
        }
    }
}

/// What people copy with an address.
const BEFORE: &[char] = &['<', '«', '“', '„', '"', '\'', '(', '['];
const BEHIND: &[char] = &['>', '»', '”', '“', '"', '\'', ')', ']', ',', ';', '.', '!'];
/// Longer than any real one.
const LONGEST: usize = 2000;

/// Finds the address also in a sentence, like `web::advice`.
pub fn read(text: &str) -> Result<Pasted, Fault> {
    let mut fault = Fault::NoAddress;
    for (site, path) in text.split_whitespace().filter_map(address) {
        let site = site.to_ascii_lowercase();
        let site = site.strip_prefix("www.").unwrap_or(&site);
        if let Some(host) = Host::ALL.into_iter().find(|host| host.name() == site) {
            return read_path(host, path);
        }
        // Both have single files.
        if site == "gist.github.com" || site.ends_with(".githubusercontent.com") {
            return Err(Fault::OneState);
        }
        fault = Fault::OtherHost;
    }
    Err(fault)
}

/// The site and the path in a word, if it is an address.
fn address(word: &str) -> Option<(&str, &str)> {
    let word = word.split(['?', '#']).next()?;
    let (is_whole, rest) = match word.split_once("://") {
        Some((_, rest)) => (true, rest),
        None => (false, word.trim_start_matches(BEFORE)),
    };
    let rest = rest.split(['"', '<', '>']).next()?;
    let rest = rest.trim_end_matches(BEHIND);
    let (site, path) = rest.split_once('/').unwrap_or((rest, ""));
    if is_whole {
        // What stands before an `@` is a name for signing in.
        let site = site.rsplit('@').next()?;
        return (!site.is_empty()).then_some((site, path));
    }
    if site.contains('@') {
        // Like "git@github.com:owner/name.git"; without a path it is mail.
        let (site, path) = rest.split_once(':')?;
        return path
            .contains('/')
            .then_some((site.rsplit('@').next()?, path));
    }
    let (_, end) = site.rsplit_once('.')?;
    end.starts_with(|first: char| first.is_alphabetic())
        .then_some((site, path))
}

fn read_path(host: Host, path: &str) -> Result<Pasted, Fault> {
    let nowhere = || nothing_at(host);
    if path.len() > LONGEST {
        return Err(nowhere());
    }
    let path = path.trim_end_matches('/');
    let parts: Vec<_> = path.split('/').collect();
    let (repo, page) = match host {
        // Its groups can have groups, so a hyphen ends the name of a project.
        Host::GitLab => match parts.iter().position(|part| *part == "-") {
            Some(end) => (&parts[..end], &parts[end + 1..]),
            None => (&parts[..], &[][..]),
        },
        _ => parts.split_at(parts.len().min(2)),
    };
    let repo = repo.join("/");
    let repo = repo.strip_suffix(".git").unwrap_or(&repo);
    if !repo.contains('/') {
        let host = host.name().to_owned();
        return Err(Fault::Incomplete { host });
    }
    if !repo.split('/').all(is_name) {
        return Err(nowhere());
    }
    let text = |parts: &[&str]| decode(&parts.join("/")).ok_or_else(nowhere);
    let part = match (host, page) {
        (_, []) => Part::Whole,
        (Host::GitHub, ["releases"] | ["releases", "latest"]) => Part::Latest,
        (Host::GitHub | Host::Codeberg, ["releases", "tag", tag @ ..]) => Part::Tag(text(tag)?),
        (Host::GitLab, ["releases" | "tags", tag @ ..]) if !tag.is_empty() => Part::Tag(text(tag)?),
        (Host::GitHub | Host::GitLab, ["tree", rest @ ..] | ["blob", rest @ .., _]) => {
            tree(text(rest)?, None)?
        }
        (Host::GitHub, ["archive", rest @ ..]) => archive(&rest.join("/"), host)?,
        // These two look alike for a folder and for a file.
        (Host::Codeberg, ["src", "branch", rest @ .., "plugin.toml"])
        | (Host::Codeberg, ["src", "branch", rest @ ..]) => tree(text(rest)?, Some(Kind::Branch))?,
        (Host::Codeberg, ["src", "tag", rest @ .., "plugin.toml"])
        | (Host::Codeberg, ["src", "tag", rest @ ..]) => tree(text(rest)?, Some(Kind::Tag))?,
        _ => return Err(Fault::OneState),
    };
    let path = repo.to_owned();
    Ok(Pasted {
        repo: Repo { host, path },
        part,
    })
}

/// The link of a "Download ZIP".
fn archive(file: &str, host: Host) -> Result<Part, Fault> {
    let name = file
        .strip_suffix(".zip")
        .or_else(|| file.strip_suffix(".tar.gz"));
    let name = decode(name.ok_or(Fault::OneState)?).ok_or_else(|| nothing_at(host))?;
    match name.strip_prefix(Kind::Tag.prefix()) {
        Some(tag) => Ok(Part::Tag(tag.to_owned())),
        None => tree(name, None),
    }
}

/// A commit is refused, because GitHub serves those of any fork under the name of the original.
fn tree(rest: String, kind: Option<Kind>) -> Result<Part, Fault> {
    let named = [Kind::Branch, Kind::Tag].into_iter().find_map(|kind| {
        let rest = rest.strip_prefix(kind.prefix())?;
        Some((rest.to_owned(), Some(kind)))
    });
    let (rest, kind) = named.unwrap_or((rest, kind));
    match rest.split('/').next().is_some_and(is_commit) {
        true => Err(Fault::OneState),
        false => Ok(Part::Tree { rest, kind }),
    }
}

/// The whole number of a commit, with SHA-1 or SHA-256.
pub fn is_commit(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_name(part: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
    !matches!(part, "" | "." | "..") && part.bytes().all(is_plain)
}

/// Without the `%` of an address. None: it could lead out of the repository, or it is no text.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.chars();
    while let Some(letter) = rest.next() {
        if letter == '%' {
            let (high, low) = (rest.next()?.to_digit(16)?, rest.next()?.to_digit(16)?);
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.extend(letter.encode_utf8(&mut [0; 4]).bytes());
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    let is_part = |part: &str| !matches!(part, "" | "." | "..");
    let is_safe = !text.contains(|letter: char| letter == '\\' || letter.is_control());
    (is_safe && text.split('/').all(is_part)).then_some(text)
}

fn nothing_at(host: Host) -> Fault {
    let host = host.name().to_owned();
    Fault::NoPage { host }
}
