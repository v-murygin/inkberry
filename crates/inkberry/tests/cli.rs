use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Output};

use inkberry_core::panel::known;

fn inkberry(arg: impl AsRef<OsStr>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .arg(arg)
        .output()
        .expect("the program starts")
}

#[test]
fn version_is_printed() {
    let output = inkberry("--version");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!("inkberry ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn every_command_explains_itself() {
    let help = |args: &[&str]| {
        let mut inkberry = Command::new(env!("CARGO_BIN_EXE_inkberry"));
        let output = inkberry.args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let all = help(&["--help"]);
    assert_eq!(all, help(&["-h"]));
    for command in ["render", "new", "check", "load", "dev", "run", "panel"] {
        let text = help(&[command, "--help"]);
        assert!(
            text.starts_with(&format!("usage: inkberry {command} ")),
            "{text}"
        );
        assert!(text.lines().count() > 2, "{text}");
        assert!(
            all.contains(&format!("\n       inkberry {command} ")),
            "{all}"
        );
    }
    assert!(help(&["dev", "weather", "--help"]).contains("8080"));
    assert_eq!(help(&["panel", "test", "--help"]), help(&["panel", "-h"]));
}

#[test]
fn an_unknown_command_shows_the_usage() {
    let not_utf8 = OsStr::from_bytes(b"\xff");
    let incomplete = ["render", "check", "load", "new", "dev", "run", "panel"].map(OsStr::new);
    for command in [OsStr::new("dance"), not_utf8]
        .into_iter()
        .chain(incomplete)
    {
        let output = inkberry(command);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("usage: inkberry"), "{stderr}");
        assert_eq!(output.status.code(), Some(2));
    }
}

#[test]
fn options_that_do_not_fit_show_the_usage() {
    for command in [
        &["run", "folder", "--panel"][..],
        &["run", "folder", "--port"],
        &["run", "folder", "--port", "many"],
        &["run", "folder", "--port", "70000"],
        &["run", "folder", "--slow"],
        &["panel", "list", "--slow"],
        &["panel", "test", "--slow"],
        &["panel", "test", "--fast", "--partial"],
        &["panel", "test", "--panel"],
        &["check", "weather", "--fast"],
        &["check", "github.com/mila-example/rates", "--json"],
    ] {
        let mut inkberry = Command::new(env!("CARGO_BIN_EXE_inkberry"));
        let output = inkberry.args(command).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{command:?}");
    }
}

/// The installer reads these lines: the name, a colon, and what a person reads.
#[test]
fn the_known_panels_are_listed() {
    let mut inkberry = Command::new(env!("CARGO_BIN_EXE_inkberry"));
    let output = inkberry.args(["panel", "list"]).output().unwrap();
    let lines = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = lines.lines().collect();
    assert_eq!(lines.len(), known().len());
    assert_eq!(
        lines[0],
        "inky-impression-7.3-e673: Inky Impression 7.3\", Spectra 6"
    );
    let other = "waveshare-7.5-v2: Waveshare 7.5\" V2, black and white (untested)";
    assert!(lines.contains(&other));
    let names = lines
        .iter()
        .map(|line| line.split_once(": ").expect("a name").1);
    // The installer asks for the size, and then for one of the names with it.
    for name in names.clone() {
        let (before, _) = name.split_once('"').expect("inches");
        let (_, size) = before.rsplit_once(' ').unwrap();
        assert!(size.parse::<f64>().is_ok(), "{name}");
        assert!(!size.ends_with(".0"), "{name}");
    }
    assert_eq!(names.collect::<BTreeSet<_>>().len(), lines.len());
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn a_virtual_panel_needs_a_second_port() {
    for options in [&["--virtual"][..], &["--virtual", "--slow"]] {
        let mut inkberry = Command::new(env!("CARGO_BIN_EXE_inkberry"));
        let inkberry = inkberry.args(["run", "no such folder", "--port", "65535"]);
        let output = inkberry.args(options).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stderr, "there is no port above this one\n", "{options:?}");
        assert_eq!(output.status.code(), Some(1));
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn a_panel_needs_a_board() {
    for command in [
        &["run", "no such folder"][..],
        &["run", "no such folder", "--panel", "waveshare-7.5-v2"],
        &["panel", "find"],
        &["panel", "test"],
        &["panel", "test", "--fast"],
        &["panel", "test", "--panel", "waveshare-7.3-e"],
        &["panel", "test", "--partial", "--panel", "waveshare-7.5-v2"],
    ] {
        let mut inkberry = Command::new(env!("CARGO_BIN_EXE_inkberry"));
        let output = inkberry.args(command).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let instead = match command[0] {
            "run" => "; --virtual shows a panel in the browser instead",
            _ => "",
        };
        assert_eq!(stderr, format!("needs a Raspberry Pi{instead}\n"));
        assert_eq!(output.status.code(), Some(1));
    }
}

#[test]
fn load_wants_a_whole_fingerprint() {
    for (pair, says) in [
        ("192.168.1.20:8006", "has no `=`"),
        (
            "192.168.1.20:8006=AB:CD",
            "the fingerprint of 192.168.1.20:8006: not 32 pairs",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_inkberry"))
            .args(["load", "weather", "--trust", pair])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr.contains(says), "{stderr}");
    }
}

/// Whoever looks at the list of processes would read it, and the shell would keep it.
#[test]
fn load_takes_no_key_from_the_command_line() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/plugins/house");
    let load = |set: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_inkberry"))
            .args(["load", folder, "--set", set])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{set}");
        String::from_utf8(output.stderr).unwrap()
    };
    let told = load("token=abc-123");
    assert!(told.contains("INKBERRY_SECRET_TOKEN"), "{told}");
    assert!(!told.contains("abc-123"), "{told}");
    let told = load("tokens=1");
    assert!(told.contains("there is no setting `tokens`"), "{told}");
}
