use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
