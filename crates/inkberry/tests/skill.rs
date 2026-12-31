//! The skill for AI assistants: its form, and that its text says what the program does.

use std::fs;
use std::path::{Path, PathBuf};

use inkberry::check::{check, for_others};
use inkberry::plugins::read;
use inkberry_core::manifest::Manifest;

const TOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const FORMAT: &str = include_str!("../../../skills/inkberry-plugin/references/format.md");
const SKILL: &str = include_str!("../../../skills/inkberry-plugin/SKILL.md");

fn skill() -> PathBuf {
    Path::new(TOP).join("skills/inkberry-plugin")
}

/// Every file below `folder` with this ending, without hidden folders and what was built.
fn files(folder: &Path, ending: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let paths = paths.filter(|path| {
        let name = path.file_name().unwrap().to_string_lossy();
        !name.starts_with('.') && name != "target"
    });
    paths
        .flat_map(|path| match path.is_dir() {
            true => files(&path, ending),
            false => Vec::from_iter(
                path.extension()
                    .is_some_and(|its| its == ending)
                    .then_some(path),
            ),
        })
        .collect()
}

/// Whether `word` stands in the text and not only as a part of a longer one.
fn has_word(text: &str, word: &str) -> bool {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '-';
    text.match_indices(word).any(|(start, _)| {
        !text[..start].ends_with(is_part) && !text[start + word.len()..].starts_with(is_part)
    })
}

/// What stands between backticks.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

#[test]
fn the_skill_has_the_open_form() {
    let (head, body) = SKILL
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---\n")
        .unwrap();
    let fields: Vec<_> = head
        .lines()
        .map(|line| line.split_once(": ").unwrap())
        .collect();
    let known = [
        "name",
        "description",
        "license",
        "compatibility",
        "metadata",
        "allowed-tools",
    ];
    for (field, text) in &fields {
        assert!(known.contains(field), "{field}");
        // A strict reader of YAML would see another field in it.
        assert!(!text.contains(": ") && !text.contains(" #"), "{text}");
    }
    let find = |name: &str| fields.iter().find(|(field, _)| *field == name).unwrap().1;
    let name = find("name");
    assert_eq!(Some(name), skill().file_name().unwrap().to_str());
    let is_plain = |byte: u8| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-');
    assert!((1..=64).contains(&name.len()) && name.bytes().all(is_plain));
    assert!(!name.starts_with('-') && !name.ends_with('-') && !name.contains("--"));
    assert!((1..=1024).contains(&find("description").chars().count()));
    assert!((1..=500).contains(&find("compatibility").chars().count()));
    assert!(SKILL.lines().count() < 200);
    assert!(!body.trim().is_empty());
}

#[test]
fn it_names_the_version_that_it_describes() {
    let version = env!("CARGO_PKG_VERSION");
    let line = SKILL
        .lines()
        .find(|line| line.starts_with("compatibility: "));
    assert!(line.unwrap().contains(&format!("Inkberry {version}.")));

    let toolchain = fs::read_to_string(Path::new(TOP).join("rust-toolchain.toml")).unwrap();
    let rust = toolchain
        .lines()
        .find_map(|line| line.strip_prefix("channel = "));
    let rust = rust.unwrap().trim_matches('"');
    let guide = fs::read_to_string(Path::new(TOP).join("docs/plugins.md")).unwrap();
    for text in [SKILL, &guide] {
        assert!(text.contains(&format!("rustup toolchain install {rust} ")));
        assert!(text.contains(&format!("cargo +{rust} install --locked --git https://")));
        assert!(text.contains(&format!(" --tag v{version} inkberry\n")));
    }
}

#[test]
fn its_links_lead_somewhere() {
    // The README is a form: its links lead to files of the plugin that is made with it.
    let mut texts = files(&skill(), "md");
    texts.retain(|path| !path.ends_with("assets/README.md"));
    assert_eq!(texts.len(), 2);
    let page = Path::new(TOP).join("docs/plugins-for-assistants.md");
    let mut count = 0;
    for path in texts.iter().chain([&page]) {
        let text = fs::read_to_string(path).unwrap();
        for link in text.split("](").skip(1) {
            let link = link.split(')').next().unwrap();
            if link.starts_with("https://") {
                continue;
            }
            count += 1;
            // The folder is given away alone.
            assert!(path == &page || !link.contains(".."), "{link}");
            match link.strip_prefix('#') {
                Some(place) => {
                    let mut heads = text.lines().filter_map(|line| line.strip_prefix("## "));
                    let is_it = |head: &str| head.to_lowercase().replace(' ', "-") == place;
                    assert!(heads.any(is_it), "{link}");
                }
                None => {
                    let file = path.with_file_name(link);
                    assert!(file.exists(), "{}: {link}", path.display());
                }
            }
        }
    }
    assert!(count > 4);
}

/// What a message like "unknown field `x`, expected one of `a`, `b`" offers.
fn offered(manifest: &str) -> Vec<String> {
    let error = Manifest::parse(manifest).unwrap_err();
    let (_, offer) = error.split_once(", expected ").expect(&error);
    let offer = offer.split(", in `").next().unwrap();
    quoted(offer).map(str::to_owned).collect()
}

#[test]
fn the_format_is_complete() {
    for (table, some) in [
        ("", "category"),
        ("later = { zzz = 1 }", "from"),
        ("photos = { zzz = 1 }", "profile"),
        ("[credit]", "licence_url"),
        ("[[settings]]", "pictures"),
        ("[[sources]]", "every"),
        ("[[input]]", "takes_over"),
        ("[[action]]", "does"),
    ] {
        let keys = offered(&format!("{table}\nzzz = 1"));
        assert!(keys.iter().any(|key| key == some), "{table}: {keys:?}");
        for key in keys {
            let is_there =
                has_word(FORMAT, &format!("{key} =")) || FORMAT.contains(&format!("[{key}]"));
            assert!(is_there, "{table} {key}");
        }
    }
    let base = "id = \"a\"\napi = 1\nname = \"A\"\nupdate = \"1h\"\n";
    for (line, some) in [
        ("category = \"zzz\"", "entertainment"),
        ("uses = [\"zzz\"]", "photos"),
        ("[[settings]]\nkey = \"a\"\ntype = \"zzz\"", "date"),
        ("[[settings]]\nkey = \"a\"\nneeds = \"zzz\"", "color"),
        ("[[sources]]\nname = \"a\"\nformat = \"zzz\"", "calendar"),
        ("[[input]]\nkey = \"a\"\ntype = \"zzz\"", "list"),
        ("[[action]]\nid = \"a\"\ndoes = \"zzz\"", "clear"),
    ] {
        let words = offered(&format!("{base}{line}"));
        assert!(words.iter().any(|word| word == some), "{line}: {words:?}");
        for word in words {
            assert!(has_word(FORMAT, &word), "{line} {word}");
        }
    }

    let source = include_str!("../src/job/template.rs");
    let names = |call: &str| {
        let names = source
            .split(call)
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap());
        names.collect::<Vec<_>>()
    };
    let more = FORMAT
        .lines()
        .find(|line| line.starts_with("- Available filters: "));
    let filters = names("add_filter(\"");
    assert!(filters.len() > 15);
    for filter in filters {
        let is_there = FORMAT.split('|').any(|rest| {
            let rest = rest.strip_prefix(filter);
            rest.is_some_and(|rest| {
                !rest.starts_with(|next: char| next.is_alphanumeric() || next == '_')
            })
        });
        assert!(is_there || has_word(more.unwrap(), filter), "{filter}");
    }
    let functions = names("add_function(\"");
    assert_eq!(functions.len(), 4);
    for function in functions {
        let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
        let call = format!("{function}(");
        let mut calls = FORMAT.match_indices(&call).map(|(at, _)| at);
        assert!(
            calls.any(|at| !FORMAT[..at].ends_with(is_part)),
            "{function}"
        );
    }

    let themes = fs::read_to_string(Path::new(TOP).join("docs/themes.md")).unwrap();
    for (chapter, some) in [("## Parts\n", "headline"), ("## Colours\n", "--on-field")] {
        let (_, text) = themes.split_once(chapter).unwrap();
        let text = text.split("\n## ").next().unwrap();
        let rows = text.lines().filter_map(|line| line.strip_prefix("| "));
        let first: Vec<_> = rows
            .flat_map(|row| quoted(row.split(" | ").next().unwrap()))
            .collect();
        assert!(first.contains(&some), "{first:?}");
        for name in first {
            assert!(has_word(FORMAT, name), "{name}");
        }
    }
}

#[test]
fn its_example_passes_check() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("skill-example");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    let files = FORMAT.split("\n**`news/").skip(1);
    let count = files
        .map(|file| {
            let (name, rest) = file.split_once("`**\n\n```").unwrap();
            let (_, rest) = rest.split_once('\n').unwrap();
            let (text, _) = rest.split_once("\n```").unwrap();
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        })
        .count();
    assert_eq!(count, 7);
    let plugin = read(&folder).unwrap();
    let verdict = check(Path::new(env!("CARGO_BIN_EXE_inkberry")), &plugin, true);
    assert_eq!((verdict.problems, verdict.hints), (vec![], vec![]));
    assert!(verdict.pictures > 0);
    // The text of a licence would only take space there.
    fs::write(folder.join("LICENSE"), "MIT").unwrap();
    assert_eq!(for_others(&plugin, &folder), []);
}

#[test]
fn there_is_one_copy() {
    let texts = files(Path::new(TOP), "md");
    let is_copy = |path: &PathBuf| {
        let text = fs::read_to_string(path).unwrap();
        text.lines()
            .any(|line| line.starts_with("# Task: write a plugin"))
    };
    let copies: Vec<_> = texts.into_iter().filter(is_copy).collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
}
