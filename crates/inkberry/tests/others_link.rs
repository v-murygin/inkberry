//! What a pasted link means.

use inkberry::others::link::{Kind, Part, Pasted, read};
use inkberry::others::{Fault, Host, Repo};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn pasted(host: Host, path: &str, part: Part) -> Result<Pasted, Fault> {
    let path = path.to_owned();
    Ok(Pasted {
        repo: Repo { host, path },
        part,
    })
}

fn tree(rest: &str, kind: Option<Kind>) -> Part {
    let rest = rest.to_owned();
    Part::Tree { rest, kind }
}

fn tag(name: &str) -> Part {
    Part::Tag(name.to_owned())
}

fn nothing_at(host: Host) -> Result<Pasted, Fault> {
    let host = host.name().to_owned();
    Err(Fault::NoPage { host })
}

#[test]
fn every_form_of_a_link_is_read() {
    use Host::{Codeberg, GitHub, GitLab};
    let branch = Some(Kind::Branch);
    for (link, host, path, part) in [
        ("github.com/o/r", GitHub, "o/r", Part::Whole),
        (
            "github.com/o/r/tree/main",
            GitHub,
            "o/r",
            tree("main", None),
        ),
        (
            "github.com/o/r/tree/feature/rates/plugin",
            GitHub,
            "o/r",
            tree("feature/rates/plugin", None),
        ),
        (
            "github.com/o/r/blob/main/frames/rates/plugin.toml",
            GitHub,
            "o/r",
            tree("main/frames/rates", None),
        ),
        (
            "github.com/o/r/blob/main/README.md",
            GitHub,
            "o/r",
            tree("main", None),
        ),
        (
            "github.com/o/r/tree/refs/heads/main/rates",
            GitHub,
            "o/r",
            tree("main/rates", branch),
        ),
        (
            "github.com/o/r/releases/tag/v1.2.0",
            GitHub,
            "o/r",
            tag("v1.2.0"),
        ),
        (
            "github.com/o/r/releases/tag/rates%2Fv1",
            GitHub,
            "o/r",
            tag("rates/v1"),
        ),
        (
            "github.com/o/r/archive/refs/tags/v1.2.0.zip",
            GitHub,
            "o/r",
            tag("v1.2.0"),
        ),
        (
            "github.com/o/r/archive/refs/heads/main.zip",
            GitHub,
            "o/r",
            tree("main", branch),
        ),
        (
            "github.com/o/r/archive/refs/heads/feature/rates.tar.gz",
            GitHub,
            "o/r",
            tree("feature/rates", branch),
        ),
        ("github.com/o/r/releases", GitHub, "o/r", Part::Latest),
        (
            "github.com/o/r/releases/latest",
            GitHub,
            "o/r",
            Part::Latest,
        ),
        ("gitlab.com/g/p", GitLab, "g/p", Part::Whole),
        (
            "gitlab.com/g/more/still/p",
            GitLab,
            "g/more/still/p",
            Part::Whole,
        ),
        (
            "gitlab.com/g/more/p/-/tree/main/frames/rates",
            GitLab,
            "g/more/p",
            tree("main/frames/rates", None),
        ),
        (
            "gitlab.com/g/p/-/blob/main/rates/plugin.toml",
            GitLab,
            "g/p",
            tree("main/rates", None),
        ),
        ("gitlab.com/g/p/-/tags/v1", GitLab, "g/p", tag("v1")),
        ("gitlab.com/g/p/-/releases/v1", GitLab, "g/p", tag("v1")),
        ("codeberg.org/o/r", Codeberg, "o/r", Part::Whole),
        (
            "codeberg.org/o/r/src/branch/main",
            Codeberg,
            "o/r",
            tree("main", branch),
        ),
        (
            "codeberg.org/o/r/src/branch/main/rates/plugin.toml",
            Codeberg,
            "o/r",
            tree("main/rates", branch),
        ),
        (
            "codeberg.org/o/r/src/tag/v1/rates",
            Codeberg,
            "o/r",
            tree("v1/rates", Some(Kind::Tag)),
        ),
        (
            "codeberg.org/o/r/releases/tag/v1",
            Codeberg,
            "o/r",
            tag("v1"),
        ),
    ] {
        let expected = pasted(host, path, part);
        for text in [
            link.to_owned(),
            format!("https://{link}"),
            format!("http://www.{link}/"),
            format!("HTTPS://{link}?tab=readme-ov-file#readme"),
            format!(" \n{link}/?a=b/c\t"),
            format!("My plugin (https://{link}), for your panel."),
            format!("Look at “{link}”."),
            format!("[rates](https://{link}) e.g. from https://example.org/a"),
            format!("<a href=\"https://{link}\">rates</a>"),
        ] {
            assert_eq!(read(&text), expected, "{text}");
        }
    }
    let whole = pasted(GitHub, "mila-example/ink.berry_1", Part::Whole);
    for text in [
        "https://github.com/mila-example/ink.berry_1.git",
        "GitHub.com/mila-example/ink.berry_1.git/",
        "git@github.com:mila-example/ink.berry_1.git",
        "git clone ssh://git@github.com/mila-example/ink.berry_1.git",
        "https://mila:secret@github.com/mila-example/ink.berry_1",
    ] {
        assert_eq!(read(text), whole, "{text}");
    }
    let group = pasted(GitLab, "g/more/p", Part::Whole);
    assert_eq!(read("git@gitlab.com:g/more/p.git"), group);
}

#[test]
fn a_commit_is_no_link() {
    for link in [
        format!("github.com/o/r/commit/{SHA}"),
        format!("github.com/o/r/tree/{SHA}"),
        format!("github.com/o/r/tree/{}/rates", SHA.to_uppercase()),
        format!("github.com/o/r/blob/{SHA}/rates/plugin.toml"),
        format!("github.com/o/r/archive/{SHA}.zip"),
        format!("github.com/o/r/archive/refs/heads/{SHA}.zip"),
        format!("gitlab.com/g/p/-/commit/{SHA}"),
        format!("gitlab.com/g/p/-/tree/{SHA}"),
        format!("gitlab.com/g/p/-/blob/{SHA}/plugin.toml"),
        format!("gitlab.com/g/p/-/archive/{SHA}/p-{SHA}.zip"),
        format!("codeberg.org/o/r/commit/{SHA}"),
        format!("codeberg.org/o/r/src/commit/{SHA}/rates"),
        format!("codeberg.org/o/r/src/branch/{SHA}"),
        format!("codeberg.org/o/r/archive/{SHA}.zip"),
        // One of a repository with SHA-256.
        format!("codeberg.org/o/r/src/branch/{SHA}{}", &SHA[..24]),
    ] {
        assert_eq!(read(&link), Err(Fault::OneState), "{link}");
    }
    let branch = pasted(Host::GitHub, "o/r", tree("0123456", None));
    assert_eq!(read("github.com/o/r/tree/0123456"), branch);
}

#[test]
fn other_hosts_are_sent_to_the_file() {
    for link in [
        "https://example.org/o/r",
        "example.org",
        "https://github.com.example.org/o/r",
        "https://github.com@example.org/o/r",
        "https://github.com:secret@example.org/o/r",
        "https://notgithub.com/o/r",
        "https://github.com:8443/o/r",
        "https://example.org/?from=https://github.com/o/r",
        "git@example.org:o/r.git",
        "http://192.168.1.5/o/r",
    ] {
        assert_eq!(read(link), Err(Fault::OtherHost), "{link}");
    }
    for link in [
        "https://gist.github.com/mila-example/0123456789abcdef",
        "https://raw.githubusercontent.com/o/r/main/plugin.toml",
        "https://github.com/o/r/releases/download/v1/rates.zip",
        "https://github.com/o/r/releases/latest/download/rates.zip",
        "https://github.com/o/r/pull/5",
        "https://gitlab.com/g/p/-/releases",
        "https://gitlab.com/g/p/-/snippets/12",
        "https://codeberg.org/o/r/raw/branch/main/plugin.toml",
    ] {
        assert_eq!(read(link), Err(Fault::OneState), "{link}");
    }
    for text in [
        "",
        "  \n",
        "rates",
        "a plugin by Mila",
        "mila@example.org",
        "https://",
        "1.5",
    ] {
        assert_eq!(read(text), Err(Fault::NoAddress), "{text}");
    }
}

#[test]
fn half_a_link_leads_nowhere() {
    for host in Host::ALL {
        for path in ["", "/", "/o", "/o/", "/o//"] {
            let link = format!("https://{}{path}", host.name());
            let host = host.name().to_owned();
            assert_eq!(read(&link), Err(Fault::Incomplete { host }), "{link}");
        }
    }
    for path in ["tree", "tree/", "releases/tag/", "archive/refs/heads/.zip"] {
        let link = format!("https://github.com/o/r/{path}");
        assert_eq!(read(&link), nothing_at(Host::GitHub), "{link}");
    }
}

#[test]
fn no_folder_leads_out() {
    for part in [
        "..", ".", "%2e%2e", "%2E.", "a\\b", "a%5Cb", "a%0Ab", "a%00b", "a%2F..", "%zz", "%ff",
        "%2",
    ] {
        for link in [
            format!("https://github.com/{part}/r"),
            format!("https://github.com/o/{part}"),
            format!("https://github.com/o/{part}/tree/main"),
            format!("https://github.com/o/r/tree/{part}"),
            format!("https://github.com/o/r/tree/main/{part}/rates"),
            format!("https://github.com/o/r/blob/main/{part}/plugin.toml"),
            format!("https://github.com/o/r/releases/tag/{part}"),
            format!("https://github.com/o/r/archive/refs/heads/{part}.zip"),
        ] {
            // Dots at the end belong to the sentence around a link.
            let host = Host::GitHub.name().to_owned();
            let expected = match link.trim_end_matches('.') {
                "https://github.com/o/" => Err(Fault::Incomplete { host }),
                _ => nothing_at(Host::GitHub),
            };
            assert_eq!(read(&link), expected, "{link}");
        }
        let link = format!("https://gitlab.com/g/{part}/p/-/tree/main");
        assert_eq!(read(&link), nothing_at(Host::GitLab), "{link}");
        let link = format!("https://codeberg.org/o/r/src/branch/main/{part}/rates");
        assert_eq!(read(&link), nothing_at(Host::Codeberg), "{link}");
    }
    let own = pasted(Host::GitHub, "o/r", tree("main/Übersicht 2", None));
    assert_eq!(
        read("https://github.com/o/r/tree/main/%C3%9Cbersicht%202"),
        own
    );
}
