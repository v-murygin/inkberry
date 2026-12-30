//! In a file of its own, because the signal is for the whole process.

use std::process::{self, Command};
use std::sync::mpsc::channel;
use std::time::Duration;

use inkberry::board::stop_on_signals;
use inkberry::run::Message;

#[test]
fn signals_ask_for_a_stop() {
    let (sender, messages) = channel();
    stop_on_signals(sender).unwrap();
    // More than once: an impatient user must not cut a refresh short. QUIT is Ctrl-\, TSTP is Ctrl-Z.
    for signal in ["-TERM", "-INT", "-HUP", "-QUIT", "-TSTP", "-TERM", "-INT"] {
        let id = process::id().to_string();
        let status = Command::new("kill").args([signal, &id]).status();
        assert!(status.unwrap().success());
        let message = messages.recv_timeout(Duration::from_secs(5));
        assert!(matches!(message, Ok(Message::Stop)), "{signal}");
    }
}
