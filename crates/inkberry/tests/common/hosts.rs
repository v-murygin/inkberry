//! Repositories on hosts that are not there, for tests that must not ask the internet.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use flate2::Compression;
use flate2::write::GzEncoder;
use inkberry::fetch::{Download, ErrorKind, Fetch, FetchError, FetchRequest, Received};

/// Pairs of path and content.
pub type Files = Vec<(String, Vec<u8>)>;

/// Answers like GitHub, GitLab and Codeberg.
#[derive(Default)]
pub struct Hosts {
    /// By host and path, like "github.com/mila-example/rates".
    repos: Mutex<BTreeMap<String, Repo>>,
    /// How many commits there ever were.
    count: AtomicUsize,
    asked: Mutex<Vec<String>>,
    /// Those that do not answer.
    silent: Mutex<Vec<String>>,
}

#[derive(Default)]
struct Repo {
    /// Like "refs/heads/main", with the commit.
    refs: BTreeMap<String, String>,
    commits: BTreeMap<String, Files>,
    /// The tag of the latest release.
    latest: Option<String>,
}

impl Hosts {
    /// A new commit with these files, to which these refs lead from now on. Gives its name.
    pub fn push(&self, repo: &str, refs: &[&str], files: &Files) -> String {
        let mut repos = self.repos.lock().unwrap();
        let count = self.count.fetch_add(1, Ordering::SeqCst);
        let commit = format!("{:040x}", 0xabc000 + count);
        let repo = repos.entry(repo.to_owned()).or_default();
        repo.commits.insert(commit.clone(), files.clone());
        for name in refs {
            if let Some(tag) = name.strip_prefix("refs/tags/") {
                repo.latest = Some(tag.to_owned());
            }
            repo.refs.insert((*name).to_owned(), commit.clone());
        }
        commit
    }

    /// Removes it, or makes it private: nobody can tell.
    pub fn remove(&self, repo: &str) {
        self.repos.lock().unwrap().remove(repo).unwrap();
    }

    /// Those that do not answer from now on.
    pub fn silence(&self, hosts: &[&str]) {
        *self.silent.lock().unwrap() = hosts.iter().map(|host| (*host).to_owned()).collect();
    }

    /// The addresses that were asked since the last time, without their "https://".
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    /// The content behind an address, or the address of a redirect.
    fn answer(&self, address: &str, body: &str) -> Option<Result<Vec<u8>, String>> {
        let repos = self.repos.lock().unwrap();
        let (address, folder) = address.split_once("?path=").unwrap_or((address, ""));
        let folder = &folder.replace("%2F", "/");
        let (host, path) = address.split_once('/')?;
        let host = match host {
            "codeload.github.com" | "raw.githubusercontent.com" => "github.com",
            host => host,
        };
        let address = format!("{host}/{path}");
        let is_its = |name: &&String| {
            let split = address.split_at_checked(name.len());
            split.is_some_and(|(its, rest)| {
                its.eq_ignore_ascii_case(name) && rest.starts_with(['/', '.'])
            })
        };
        let name = repos.keys().filter(is_its).max_by_key(|name| name.len())?;
        let repo = &repos[name];
        let rest = &address[name.len()..];
        if rest == ".git/git-upload-pack" {
            return Some(Ok(repo.list(body).into_bytes()));
        }
        if rest == "/releases/latest" {
            let tag = repo.latest.as_ref()?;
            return Some(Err(format!("https://{name}/releases/tag/{tag}")));
        }
        let rest = rest.strip_prefix("/-").unwrap_or(rest);
        let rest = ["/tar.gz/", "/archive/", "/raw/commit/", "/raw/", "/"]
            .into_iter()
            .find_map(|start| rest.strip_prefix(start))?;
        let end = rest.find(['/', '.']).unwrap_or(rest.len());
        let commit = match &rest[..end] {
            "HEAD" => repo.refs.get("refs/heads/main")?,
            name => match repo.refs.get(&format!("refs/heads/{name}")) {
                Some(commit) => commit,
                None => name,
            },
        };
        let files = repo.commits.get(commit)?;
        let rest = rest[end..].trim_start_matches('/');
        if rest.is_empty() || rest.ends_with(".tar.gz") {
            let top = format!("{}-{commit}", name.rsplit('/').next()?);
            let files = files
                .iter()
                .filter(|(path, _)| path.starts_with(folder.as_str()));
            let files = files.map(|(path, content)| (format!("{top}/{path}"), content.clone()));
            return Some(Ok(tar(&files.collect())));
        }
        let mut files = files.iter();
        let found = files.find(|(path, _)| path == rest);
        found.map(|(_, content)| Ok(content.clone()))
    }
}

impl Repo {
    /// What `ls-refs` gives.
    fn list(&self, question: &str) -> String {
        let prefixes: Vec<_> = question
            .lines()
            .filter_map(|line| Some(line.split_once("ref-prefix ")?.1))
            .collect();
        let head = self.refs.get("refs/heads/main");
        let head = head.map(|commit| ("HEAD", commit));
        let refs = self.refs.iter().map(|(name, commit)| (&**name, commit));
        let refs = head.into_iter().chain(refs);
        let refs = refs.filter(|(name, _)| prefixes.iter().any(|its| name.starts_with(its)));
        let lines = refs.map(|(name, commit)| format!("{:04x}{commit} {name}\n", 46 + name.len()));
        lines.collect::<String>() + "0000"
    }
}

impl Fetch for Hosts {
    fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        panic!("only downloads have the limits for this")
    }

    fn download(&self, asked: &Download, into: &mut dyn Write) -> Result<Received, FetchError> {
        let address = asked.url.strip_prefix("https://").unwrap();
        self.asked.lock().unwrap().push(address.to_owned());
        let host = address.split('/').next().unwrap();
        if self.silent.lock().unwrap().iter().any(|its| its == host) {
            return Err(FetchError::new(ErrorKind::NoAnswer, "nobody answers"));
        }
        let body = String::from_utf8(asked.body.unwrap_or_default().to_vec()).unwrap();
        match self.answer(address, &body) {
            None => Err(FetchError::new(ErrorKind::Status(404), "not there")),
            Some(Err(leads_to)) => Ok(Received {
                bytes: 0,
                leads_to: Some(leads_to),
            }),
            Some(Ok(content)) if content.len() as u64 > asked.largest => {
                Err(FetchError::new(ErrorKind::TooLarge, "too large"))
            }
            Some(Ok(content)) => {
                into.write_all(&content).unwrap();
                Ok(Received {
                    bytes: content.len() as u64,
                    leads_to: None,
                })
            }
        }
    }
}

/// A `.tar.gz` like that of a host. The files are of 14 December 2026.
pub fn tar(files: &Files) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (path, content) in files {
        let mut head = tar::Header::new_gnu();
        head.set_size(content.len() as u64);
        head.set_mode(0o644);
        head.set_mtime(1_797_249_600);
        tar.append_data(&mut head, path, &**content).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}
