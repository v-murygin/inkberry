use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use inkberry::plugins;
use inkberry_core::manifest::{Category, FORMAT};

const CARD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter/card");
const FILES: [&str; 4] = [
    "plugin.toml",
    "template.html",
    "locales/en.json",
    "samples/example.json",
];

/// An empty folder for one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("new-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Runs the program in `folder`.
fn inkberry(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap()
}

fn read(folder: &Path, file: &str) -> String {
    fs::read_to_string(folder.join(file)).expect(file)
}

fn count(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

#[test]
fn new_makes_a_working_plugin() {
    let folder = folder("works");
    for name in ["rates", "my/plugins/rates"] {
        let output = inkberry(&folder, &["new", name]);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        assert_eq!(output.status.code(), Some(0));
        let next = format!("Made {name}. See it with: inkberry dev {name}\n");
        assert_eq!(String::from_utf8_lossy(&output.stdout), next);
        let made = folder.join(name);
        for file in FILES {
            let expected = read(Path::new(CARD), file).replace(r#"id = "card""#, r#"id = "rates""#);
            assert_eq!(read(&made, file), expected, "{file}");
        }
        assert!(read(&made, "plugin.toml").contains(r#"id = "rates""#));
        assert_eq!(count(&made), FILES.len());
        assert_eq!(inkberry(&folder, &["check", name]).status.code(), Some(0));
    }
}

#[test]
fn a_new_plugin_has_a_version_and_the_format() {
    let folder = folder("version");
    assert_eq!(inkberry(&folder, &["new", "rates"]).status.code(), Some(0));
    let manifest = plugins::read(&folder.join("rates")).unwrap().manifest;
    assert_eq!(manifest.api, FORMAT);
    assert_eq!(manifest.version, "1.0.0".parse().ok());
    assert_eq!(manifest.category, Some(Category::Other));
    let text = read(&folder.join("rates"), "plugin.toml");
    let (before, _) = text.split_once("\n\n# For others").unwrap();
    let words = before.lines().rev().take(2).collect::<String>();
    for category in Category::ALL {
        assert!(words.contains(category.word()), "{category:?}");
    }
    // They count as soon as the sign in front is gone.
    let mut text = text;
    for start in ["author = ", "licence = \"MIT\"", "homepage = "] {
        let hidden = format!("\n# {start}");
        assert!(text.contains(&hidden), "{start}");
        text = text.replace(&hidden, &format!("\n{start}"));
    }
    fs::write(folder.join("rates/plugin.toml"), text).unwrap();
    let manifest = plugins::read(&folder.join("rates")).unwrap().manifest;
    assert!(manifest.author.is_some() && manifest.licence.is_some() && manifest.homepage.is_some());
}

#[test]
fn new_overwrites_nothing() {
    let folder = folder("refused");
    fs::create_dir(folder.join("mine")).unwrap();
    for (name, reason) in [
        ("mine", "mine: already exists"),
        ("Rates!", "`Rates!` is not made of"),
        ("weather", "`weather` is the name of a built-in plugin"),
        (
            "other/weather",
            "`weather` is the name of a built-in plugin",
        ),
        ("..", "is not made of"),
    ] {
        let output = inkberry(&folder, &["new", name]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{stderr}");
        assert_eq!(output.status.code(), Some(1), "{name}");
        assert_eq!((count(&folder), count(&folder.join("mine"))), (1, 0));
    }
}
