use std::fs;
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use inkberry_core::image::Frame;
use inkberry_core::job::JobRequest;
use inkberry_core::panel::{Description, known};
use inkberry_core::settings::Turn;

use crate::board::{self, Bench, Board, Clock, SetLight, draw_card, draw_partial};
use crate::check::{self, Problem, Verdict};
use crate::dev;
use crate::display::{Absent, Display, png};
use crate::fetch::{Live, Reach, TIME_LIMIT};
use crate::job::{self, run_job};
use crate::new;
use crate::photos;
use crate::plugins::{self, sample_requests};
use crate::run::Message;
use crate::themes;

const USAGE: &str = "usage: inkberry --version
       inkberry render <plugin> [--theme NAME] [--out DIR]
       inkberry new <folder>
       inkberry check <plugin> [--json]
       inkberry dev <plugin | list.toml> [--port N]
       inkberry run <folder> [--panel NAME] [--port N] [--virtual]
       inkberry panel list
       inkberry panel find
       inkberry panel test [--fast | --partial] [--panel NAME]";
const WRONG_USAGE: u8 = 2;
const PORT: u16 = 8080;

/// Runs the command that `args` name, without the name of the program.
pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["--version"] => {
            println!("inkberry {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["job"] => job::child(false), // only the program itself uses it, like the next two
        ["photo-job"] => job::child(true),
        ["take-photo"] => photos::intake::child(),
        ["render", plugin, ref options @ ..] => render(plugin, options),
        ["new", folder] => new(folder),
        ["check", plugin] => check(plugin, print_lines),
        ["check", plugin, "--json"] => check(plugin, print_json),
        ["dev", what] => dev(what, PORT),
        ["dev", what, "--port", port] => match port.parse() {
            Ok(port) => dev(what, port),
            Err(_) => usage(),
        },
        ["run", folder, ref options @ ..] => run_folder(Path::new(folder), options),
        ["panel", "list"] => list_panels(),
        ["panel", "find"] => done(on_board::find_panel()),
        ["panel", "test", ref options @ .., "--panel", name] => test_panel(options, Some(name)),
        ["panel", "test", ref options @ ..] => test_panel(options, None),
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(WRONG_USAGE)
}

/// Writes every picture of the plugin's samples, in its looks or in the theme that is named.
fn render(plugin: &str, options: &[&str]) -> ExitCode {
    let (mut folder, mut theme) = ("pictures", None);
    for option in options.chunks(2) {
        match option {
            ["--out", name] => folder = name,
            ["--theme", name] => match themes::check(name) {
                Ok(()) => theme = Some(*name),
                Err(error) => return fail(&error),
            },
            _ => return usage(),
        }
    }
    match try_render(plugin, theme, Path::new(folder)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => fail(&error),
    }
}

fn fail(error: &str) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}

/// Whether every picture could be made. Each problem is printed with the name of its picture.
fn try_render(name: &str, theme: Option<&str>, folder: &Path) -> Result<bool, String> {
    let plugin = plugins::open(name)?;
    let themes = theme.map_or_else(|| plugin.looks(), |theme| vec![theme]);
    let requests = sample_requests(&plugin, &themes);
    let requests = requests.map_err(|error| format!("{name}: {error}"))?;
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let (mut complete, mut written) = (true, 0);
    for (file, request) in &requests {
        match write_picture(folder, file, request) {
            Ok((is_written, problems)) => {
                written += usize::from(is_written);
                problems.iter().for_each(|p| eprintln!("{file}: {p}"));
            }
            Err(error) => {
                eprintln!("{file}: {error}");
                complete = false;
            }
        }
    }
    if written > 0 {
        println!("{written} pictures in {}", folder.display());
    }
    Ok(complete)
}

/// Gives whether there was something to show, and the problems that the picture has all the same.
fn write_picture(
    folder: &Path,
    file: &str,
    request: &JobRequest,
) -> Result<(bool, Vec<String>), String> {
    let (reply, pixels) =
        run_job(&job::own_program(), request).map_err(|error| error.to_string())?;
    if pixels.is_empty() {
        println!("{file}: nothing to show");
        return Ok((false, reply.problems));
    }
    let frame = Frame {
        width: reply.width,
        height: reply.height,
        palette: request.surface.palette,
        pixels,
    };
    fs::write(folder.join(file), png(&frame)).map_err(|error| error.to_string())?;
    Ok((true, reply.problems))
}

/// Draws every picture of the plugin's samples and prints what is wrong.
fn check(name: &str, print: fn(&Verdict)) -> ExitCode {
    let verdict = match plugins::open(name) {
        Ok(plugin) => check::check(&job::own_program(), &plugin),
        Err(text) => {
            let picture = None;
            Verdict::new(name, 0, vec![Problem { picture, text }], Vec::new())
        }
    };
    print(&verdict);
    if verdict.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_lines(verdict: &Verdict) {
    for Problem { picture, text } in &verdict.problems {
        match picture {
            Some(picture) => println!("{picture}: {text}"),
            None => println!("{text}"),
        }
    }
    for hint in &verdict.hints {
        println!("hint: {hint}");
    }
    let problems = match verdict.problems.len() {
        0 => "no problems".to_owned(),
        1 => "1 problem".to_owned(),
        count => format!("{count} problems"),
    };
    println!(
        "{}: {} pictures, {problems}",
        verdict.plugin, verdict.pictures
    );
}

fn print_json(verdict: &Verdict) {
    let json = serde_json::to_string_pretty(verdict).expect("plain data always becomes JSON");
    println!("{json}");
}

/// Makes the folder of a new plugin.
fn new(folder: &str) -> ExitCode {
    match new::create(Path::new(folder)) {
        Ok(()) => {
            println!("Made {folder}. See it with: inkberry dev {folder}");
            ExitCode::SUCCESS
        }
        Err(error) => fail(&error),
    }
}

/// Shows a plugin or a list of screens in the browser until it is stopped.
fn dev(what: &str, port: u16) -> ExitCode {
    done(dev::run(what, port))
}

/// Shows the screens of a folder until a signal asks for a stop.
fn run_folder(folder: &Path, options: &[&str]) -> ExitCode {
    let (mut name, mut port, mut is_virtual) = (None, PORT, false);
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match (*option, options.as_slice().first()) {
            ("--virtual", _) => {
                is_virtual = true;
                continue;
            }
            ("--panel", Some(panel)) => name = Some(*panel),
            ("--port", Some(number)) => match number.parse() {
                Ok(number) => port = number,
                Err(_) => return usage(),
            },
            _ => return usage(),
        }
        options.next();
    }
    done(match is_virtual {
        true => run_virtual(folder, name, port),
        false => on_board::run(folder, name, port),
    })
}

/// Has a page for this computer, one port higher than the others, in place of the panel.
fn run_virtual(folder: &Path, name: Option<&str>, port: u16) -> Result<(), String> {
    let first = known().swap_remove(0);
    let description = board::choose(Some(name.unwrap_or(&first.id)), Err(String::new()))?;
    let own = port
        .checked_add(1)
        .ok_or("there is no port above this one")?;
    let alone = TcpListener::bind((Ipv4Addr::LOCALHOST, own));
    let alone =
        alone.map_err(|error| format!("port {own}: {error}. Choose another with --port"))?;
    let (sender, messages) = channel();
    board::stop_on_signals(sender.clone())?;
    println!("The panel is at http://localhost:{own}");
    let display = Box::new(Absent {
        panel: description.panel(Turn::None),
    });
    let board = Board {
        alone: Some(alone),
        ..on_this_computer(description, display, None, port)
    };
    board::run(folder, board, sender, messages)
}

/// With everything that any computer has.
fn on_this_computer(
    description: Description,
    display: Box<dyn Display>,
    light: Option<SetLight>,
    port: u16,
) -> Board {
    if !description.tested {
        eprintln!("{}: not tested on a real panel yet", description.name);
    }
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port));
    Board {
        description,
        display,
        light,
        fetch: Arc::new(Live::new(Reach::Home, TIME_LIMIT)),
        clock: Clock::new("/run/systemd/timesync".into()),
        program: job::own_program(),
        listener: listener.map_err(|error| format!("port {port}: {error}")),
        name: board::host_name(),
        address: Box::new(board::address),
        alone: None,
        log: Box::new(|line| {
            let _ = writeln!(io::stderr(), "{line}"); // the terminal may be gone
        }),
    }
}

/// Prints every panel by the name that `--panel` takes. The installer asks with these lines.
fn list_panels() -> ExitCode {
    for Description {
        id, name, tested, ..
    } in known()
    {
        let note = if tested { "" } else { " (untested)" };
        println!("{id}: {name}{note}");
    }
    ExitCode::SUCCESS
}

fn test_panel(options: &[&str], name: Option<&str>) -> ExitCode {
    let draw: Draw = match options {
        [] => |bench, messages| draw_card(bench, false, messages),
        ["--fast"] => |bench, messages| draw_card(bench, true, messages),
        ["--partial"] => draw_partial,
        _ => return usage(),
    };
    done(on_board::test_panel(draw, name))
}

/// Draws a test on the panel and gives the lines of the report.
type Draw = fn(Bench, &Receiver<Message>) -> Result<String, String>;

fn done(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

/// What needs pins.
#[cfg(target_os = "linux")]
mod on_board {
    use std::path::Path;
    use std::sync::mpsc::channel;

    use inkberry_core::app::Event;
    use inkberry_core::panel::{Description, eeprom_number};

    use super::{Draw, on_this_computer};
    use crate::board::{self, Bench};
    use crate::display::Wall;
    use crate::hw;
    use crate::job::own_program;
    use crate::run::Message;

    /// Shows the screens of a folder on the panel until a signal asks for a stop.
    pub fn run(folder: &Path, name: Option<&str>, port: u16) -> Result<(), String> {
        let (sender, messages) = channel();
        board::stop_on_signals(sender.clone())?;
        let description = board::choose(name, hw::eeprom())?;
        let light = description.pins.light.map(hw::light).transpose()?;
        let wall = Wall {
            wires: hw::wires(&description)?,
            description: description.clone(),
        };
        let presses = sender.clone();
        hw::buttons(&description.pins.buttons, move |place, down| {
            let press = Message::Event(Event::Button { place, down });
            let _ = presses.send(press); // the loop may have ended
        })?;
        let board = on_this_computer(description, Box::new(wall), light, port);
        board::run(folder, board, sender, messages)
    }

    /// Prints what the panel says about itself. This fails only if it says nothing: then it needs
    /// its name.
    pub fn find_panel() -> Result<(), String> {
        let eeprom = hw::eeprom()?;
        eeprom_number(&eeprom).ok_or("the EEPROM of the panel is empty")?;
        let found = board::recognise(&eeprom);
        println!("{}", found.map_or_else(|error| error, |panel| panel.name));
        Ok(())
    }

    /// Draws the test card and prints what a report needs.
    pub fn test_panel(draw: Draw, name: Option<&str>) -> Result<(), String> {
        let (sender, messages) = channel();
        board::stop_on_signals(sender)?;
        let eeprom = hw::eeprom();
        let number = eeprom.as_ref().ok().and_then(eeprom_number);
        let description = board::choose(name, eeprom)?;
        if !description.tested {
            eprintln!("{}: not tested on a real panel yet", description.name);
        }
        let bench = Bench {
            wires: hw::wires(&description)?,
            light: description.pins.light.map(hw::light).transpose()?,
            description,
            program: own_program(),
        };
        let Description { name, id, .. } = &bench.description;
        let eeprom = number.map_or("no EEPROM".to_owned(), |number| format!("EEPROM {number}"));
        println!("{name} ({id}), {eeprom}");
        println!("{}", draw(bench, &messages)?);
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
mod on_board {
    use std::path::Path;

    use super::Draw;

    const NO_PINS: &str = "needs a Raspberry Pi";

    pub fn run(_: &Path, _: Option<&str>, _: u16) -> Result<(), String> {
        Err(NO_PINS.to_owned())
    }

    pub fn find_panel() -> Result<(), String> {
        Err(NO_PINS.to_owned())
    }

    pub fn test_panel(_: Draw, _: Option<&str>) -> Result<(), String> {
        Err(NO_PINS.to_owned())
    }
}
