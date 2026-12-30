//! Answers three questions on a real board: does the panel's LED light, do its buttons report,
//! and how much memory does an idle web server take?

use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["led"] => linux::led(),
        ["buttons"] => linux::buttons(),
        ["web"] => linux::web(),
        _ => {
            eprintln!("usage: board_probe led | buttons | web");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("board_probe: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> ExitCode {
    eprintln!("Linux only");
    ExitCode::FAILURE
}

#[cfg(target_os = "linux")]
mod linux {
    use std::error::Error;
    use std::fs;
    use std::net::TcpListener;
    use std::thread::{sleep, spawn};
    use std::time::{Duration, Instant};

    use axum::Router;
    use axum::response::Html;
    use axum::routing::get;
    use gpiocdev::Request;
    use gpiocdev::line::{Bias, EdgeDetection, EdgeKind, Value};

    type Result = std::result::Result<(), Box<dyn Error>>;

    const CHIP: &str = "/dev/gpiochip0";
    const CONSUMER: &str = "board_probe";
    const LED: u32 = 13;
    const BUTTONS: [(u32, &str); 4] = [(5, "A"), (6, "B"), (16, "C"), (24, "D")];

    pub fn led() -> Result {
        let led = Request::builder()
            .on_chip(CHIP)
            .with_consumer(CONSUMER)
            .with_line(LED)
            .as_output(Value::Inactive)
            .request()?;
        for flash in 1..=5 {
            println!("flash {flash}");
            led.set_lone_value(Value::Active)?;
            sleep(Duration::from_secs(1));
            led.set_lone_value(Value::Inactive)?;
            sleep(Duration::from_secs(1));
        }
        Ok(())
    }

    pub fn buttons() -> Result {
        let lines = Request::builder()
            .on_chip(CHIP)
            .with_consumer(CONSUMER)
            .with_lines(&BUTTONS.map(|(line, _)| line))
            .as_input()
            .as_active_low()
            .with_bias(Bias::PullUp)
            .with_debounce_period(Duration::from_millis(10))
            .with_edge_detection(EdgeDetection::BothEdges)
            .request()?;
        println!("press the buttons, 60 s");
        let start = Instant::now();
        while let Some(left) = Duration::from_secs(60).checked_sub(start.elapsed()) {
            if !lines.wait_edge_event(left)? {
                break;
            }
            let event = lines.read_edge_event()?;
            let name = BUTTONS
                .iter()
                .find(|(line, _)| *line == event.offset)
                .map_or("?", |(_, name)| name);
            let change = match event.kind {
                EdgeKind::Rising => "press",
                EdgeKind::Falling => "release",
            };
            println!("{name} {change} {:.3} s", start.elapsed().as_secs_f64());
        }
        Ok(())
    }

    /// Printing is left to the main thread: when the connection to the board is lost, it fails
    /// and ends the server too.
    pub fn web() -> Result {
        let listener = TcpListener::bind("127.0.0.1:8080")?;
        listener.set_nonblocking(true)?;
        println!("http://127.0.0.1:8080, 5 minutes");
        spawn(|| serve(listener).expect("the server runs"));
        for _ in 0..60 {
            print_memory();
            sleep(Duration::from_secs(5));
        }
        Ok(())
    }

    fn serve(listener: TcpListener) -> std::io::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()?;
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            axum::serve(listener, Router::new().route("/", get(page))).await
        })
    }

    /// 20 kB, about the size of a settings page.
    async fn page() -> Html<String> {
        Html("<p>Inkberry</p>\n".repeat(1250))
    }

    fn print_memory() {
        let status = fs::read_to_string("/proc/self/status").expect("Linux has /proc");
        let memory: Vec<&str> = status
            .lines()
            .filter(|line| line.starts_with("VmRSS") || line.starts_with("VmHWM"))
            .collect();
        println!("{}", memory.join("  "));
    }
}
