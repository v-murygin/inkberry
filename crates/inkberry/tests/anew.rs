//! A program that starts anew in its own place. The tests run `program` of this file for it.

use std::env;
use std::net::{TcpListener, TcpStream};
use std::process::{self, Command};
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::Duration;

use inkberry::board::{is_started_anew, start_anew, stop_on_signals};

const PORT: &str = "INKBERRY_TEST_PORT";
const SIGNAL: &str = "INKBERRY_TEST_SIGNAL";

/// The lines that it prints, each with its process id first.
fn run(signal: bool) -> (Vec<String>, u32) {
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port().to_string();
    drop(free);
    let mut program = Command::new(env::current_exe().unwrap());
    program.args(["--ignored", "--exact", "program", "--nocapture"]);
    program.env(PORT, port).env_remove(SIGNAL);
    if signal {
        program.env(SIGNAL, "1");
    }
    program.stdout(process::Stdio::piped());
    program.stderr(process::Stdio::piped());
    let program = program.spawn().unwrap();
    let id = program.id();
    let output = program.wait_with_output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let text = String::from_utf8(output.stdout).unwrap();
    let lines = text.lines().filter_map(|line| line.split_once("program: "));
    (lines.map(|(_, line)| line.to_owned()).collect(), id)
}

#[test]
fn a_new_start_has_the_same_process_and_port() {
    let (lines, id) = run(false);
    assert_eq!(lines, [format!("{id} first"), format!("{id} anew")]);
}

#[test]
fn a_signal_before_it_ends_the_program() {
    let (lines, id) = run(true);
    assert_eq!(lines, [format!("{id} first"), format!("{id} ends")]);
}

#[test]
#[ignore = "the others run it"]
fn program() {
    let Ok(port) = env::var(PORT) else {
        return;
    };
    let say = |what: &str| println!("\nprogram: {} {what}", process::id());
    let port: u16 = port.parse().unwrap();
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    if is_started_anew() {
        return say("anew");
    }
    say("first");
    // A phone that is looking.
    let _phone = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let _answer = listener.accept().unwrap();
    let (sender, messages) = channel();
    let has_signal = stop_on_signals(sender).unwrap();
    assert!(!has_signal.load(Ordering::SeqCst));
    if env::var_os(SIGNAL).is_some() {
        let id = process::id().to_string();
        let status = Command::new("kill").args(["-TERM", &id]).status();
        assert!(status.unwrap().success());
        messages.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    start_anew(&has_signal).unwrap();
    say("ends");
}
