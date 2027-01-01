use std::env;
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

use crate::board::{self, Bench, Board, Clock, Missing, SetLight, draw_card, draw_partial};
use crate::check::{self, Lack, Lines, Problem, Verdict, Weight};
use crate::dev;
use crate::display::{Absent, Display, hurried, png};
use crate::fetch::{Live, Reach, TIME_LIMIT};
use crate::job;
use crate::memory;
use crate::new;
use crate::others::{self, Host, publish};
use crate::photos;
use crate::plugins::{self, Plugin, draw_sample, has_photos, sample_requests, visible};
use crate::run::Message;
use crate::system::System;
use crate::themes;
use crate::trial;
use crate::web::live::soften;

/// The first word of a command, its forms, and what `--help` says about it.
const COMMANDS: [(&str, &[&str], &str); 9] = [
    ("--version", &["--version"], ""),
    (
        "render",
        &["render <plugin> [--theme NAME] [--out DIR]"],
        "Draws every sample of a plugin in all sizes, colours and languages.
  <plugin>      its folder, or the name of a built-in one
  --theme NAME  only in this theme: calendar, colour or board
  --out DIR     where the pictures go, otherwise the folder pictures",
    ),
    (
        "new",
        &["new <folder>"],
        "Makes the folder of a new plugin, with a page, a sample and texts.
  <folder>      its last part becomes the name: a-z, 0-9, - and _",
    ),
    (
        "check",
        &[
            "check <plugin> [--publish] [--json]",
            "check <link> [--publish]",
        ],
        "Draws every sample, shows the lines for Home, and names what is wrong.
  <plugin>      its folder, or the name of a built-in one
  <link>        its page on GitHub, GitLab or Codeberg
  --publish     also names what it lacks before others can have it
  --json        the same for programs",
    ),
    (
        "load",
        &["load <plugin> [--set KEY=VALUE]... [--trust DEVICE=FINGERPRINT]... [--sample NAME]"],
        "Asks the sites of a plugin once, shows every request, and prints the data that came.
  <plugin>      its folder, or the name of a built-in one
  --set KEY=VALUE
                a setting, otherwise those of the sample NAME or of the first one. A key for a
                service comes from the environment: INKBERRY_SECRET_API_KEY for the setting
                `api-key`
  --trust DEVICE=FINGERPRINT
                a device at home that has made its certificate itself, by host and port, and the
                SHA-256 of that certificate. Without it `load` tells what to write here
  --sample NAME writes the data and pictures into samples/NAME.json and beside it",
    ),
    (
        "dev",
        &["dev <plugin | list.toml> [--port N]"],
        "Shows a plugin or a list of them on a virtual panel in the browser. It draws again after
every change of a file. Ctrl+C ends it.
  --port N      if 8080 is taken; the page is then at http://localhost:N",
    ),
    (
        "run",
        &["run <folder> [--panel NAME] [--port N] [--virtual [--slow]]"],
        "Shows the plugins on the panel, with the settings in this folder, until it is stopped.
  --panel NAME  one of `inkberry panel list`, if it is not found by itself
  --port N      of the pages for the phone, otherwise 8080
  --virtual     without a panel: it is a page of this computer, one port higher
  --slow        with --virtual: it takes as long as a real one",
    ),
    (
        "panel",
        &[
            "panel list",
            "panel find",
            "panel test [--fast | --partial] [--panel NAME]",
        ],
        "list names the known panels, find the one on this board, and test draws a card on it.
  --fast        in the fast mode
  --partial     only a part of the panel, if it can do that
  --panel NAME  one of `inkberry panel list`, if it is not found by itself",
    ),
    (
        "catalog",
        &[
            "catalog picture <plugin>",
            "catalog check <plugins> [--before FILE] [--first FILE]",
            "catalog make <plugins> <list> --link LINK --commit COMMIT [--withdrawn FILE]
                      [--first FILE]",
            "catalog take <link> <plugins>",
        ],
        "For a repository that offers plugins to all boards, with a folder for each of them.
picture draws the first sample of a plugin as its picture.png. check looks at every plugin and
says what it may do. make writes the list that the boards read. take copies a plugin from the
repository of its author. Only take asks the internet.
  <plugin>      its folder
  <plugins>     the folder in which those of the plugins are
  <list>        the folder for plugins.json and the pictures. What has not changed since the list
                that is there keeps its commit
  <link>        its page on GitHub, GitLab or Codeberg
  --before FILE checks only what is not in this older plugins.json
  --link LINK   the page of <plugins>, like https://github.com/OWNER/REPO/tree/main/plugins
  --commit COMMIT
                the one that has the plugins as they are here
  --withdrawn FILE
                what nobody should have any more
  --first FILE  the ids of the plugins that a board offers first, in this order",
    ),
];
const WRONG_USAGE: u8 = 2;
const PORT: u16 = 8080;

/// Runs the command that `args` name, without the name of the program.
pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.iter().any(|arg| ["--help", "-h"].contains(arg)) {
        return help(args[0]);
    }
    match args[..] {
        ["--version"] => {
            println!("inkberry {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["job"] => job::child(false), // only the program itself uses it, like the next ones
        ["photo-job"] => job::child(true),
        ["take-photo"] => photos::intake::child(),
        ["shrink-picture", pixels] => photos::intake::child_that_shrinks(pixels),
        ["load-job"] => job::load::child(),
        ["render", plugin, ref options @ ..] => render(plugin, options),
        ["new", folder] => new(folder),
        ["check", link] if is_link(link) => others::check_link(link, false),
        ["check", link, "--publish"] if is_link(link) => others::check_link(link, true),
        ["check", link, ..] if is_link(link) => usage(),
        ["check", plugin, ref options @ ..] => check(plugin, options),
        ["load", plugin, ref options @ ..] => load(plugin, options),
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
        ["catalog", ref rest @ ..] => catalog(rest),
        _ => usage(),
    }
}

/// The forms of one command, or of all.
fn forms(command: Option<&str>) -> String {
    let commands = COMMANDS.iter();
    let commands = commands.filter(|(name, ..)| command.is_none_or(|its| its == *name));
    let forms: Vec<_> = commands.flat_map(|(_, forms, _)| *forms).copied().collect();
    format!("usage: inkberry {}", forms.join("\n       inkberry "))
}

fn help(command: &str) -> ExitCode {
    match COMMANDS.iter().find(|(name, ..)| *name == command) {
        Some((name, _, text)) => println!("{}\n\n{text}", forms(Some(name))),
        None => println!("{}\n\ninkberry COMMAND --help explains one", forms(None)),
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("{}", forms(None));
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

fn load(plugin: &str, options: &[&str]) -> ExitCode {
    let (mut set, mut trust, mut sample) = (Vec::new(), Vec::new(), None);
    for option in options.chunks(2) {
        match option {
            ["--set", pair] => set.push(*pair),
            ["--trust", pair] => trust.push(*pair),
            ["--sample", name] => sample = Some(*name),
            _ => return usage(),
        }
    }
    done(trial::run(plugin, &set, &trust, sample))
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
    let (mut complete, mut written, mut empty) = (true, 0, Vec::new());
    for (file, request) in &requests {
        match write_picture(folder, file, &plugin, request) {
            Ok((is_written, problems)) => {
                match is_written {
                    true => written += 1,
                    false => empty.push(file),
                }
                problems.iter().for_each(|p| eprintln!("{file}: {p}"));
            }
            Err(error) => {
                eprintln!("{file}: {error}");
                complete = false;
            }
        }
    }
    if let Some(first) = empty.first() {
        println!("{} with nothing to show, like {first}", empty.len());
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
    plugin: &Plugin,
    request: &JobRequest,
) -> Result<(bool, Vec<String>), String> {
    let (picture, problems) = draw(&job::own_program(), plugin, request)?;
    if let Some(picture) = &picture {
        fs::write(folder.join(file), picture).map_err(|error| error.to_string())?;
    }
    Ok((picture.is_some(), problems))
}

/// A sample as a PNG, or None if it shows nothing, and the problems that it has all the same.
pub(crate) fn draw(
    program: &Path,
    plugin: &Plugin,
    request: &JobRequest,
) -> Result<(Option<Vec<u8>>, Vec<String>), String> {
    let (reply, pixels) =
        draw_sample(program, plugin, request).map_err(|error| error.to_string())?;
    if pixels.is_empty() {
        return Ok((None, reply.problems));
    }
    let frame = Frame {
        width: reply.width,
        height: reply.height,
        palette: request.surface.palette,
        pixels,
    };
    let mut picture = png(&frame);
    // Nobody could judge a photo in the pure colours.
    if has_photos(&plugin.manifest, &request.data) {
        soften(&mut picture, frame.palette);
    }
    Ok((Some(picture), reply.problems))
}

/// With or without `https://`, and as git writes it.
fn is_link(name: &str) -> bool {
    let place = name.trim_start_matches("www.").trim_start_matches("git@");
    let mut hosts = Host::ALL.into_iter();
    name.starts_with("https://")
        || hosts.any(|host| {
            let rest = place.strip_prefix(host.name());
            rest.is_some_and(|rest| rest.starts_with(['/', ':']))
        })
}

/// Draws every picture of the plugin's samples and prints what is wrong.
fn check(name: &str, options: &[&str]) -> ExitCode {
    let (mut for_others, mut print) = (false, print_lines as fn(&Verdict));
    for option in options {
        match *option {
            "--publish" => for_others = true,
            "--json" => print = print_json,
            _ => return usage(),
        }
    }
    let verdict = match plugins::open(name) {
        Ok(plugin) => {
            let verdict = check::check(&job::own_program(), &plugin, true);
            match for_others {
                true => verdict.with_lacks(&plugin, Path::new(name)),
                false => verdict,
            }
        }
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

/// Also for `others::check_link`.
pub(crate) fn print_lines(verdict: &Verdict) {
    for Lines {
        sample,
        lang,
        lines,
    } in &verdict.home
    {
        let lines = match lines.is_empty() {
            true => "only the name".to_owned(),
            false => lines.join(" / "),
        };
        println!("Home, {sample}, {lang}: {}", visible(&lines));
    }
    for Problem { picture, text } in &verdict.problems {
        let text = visible(text);
        match picture {
            Some(picture) => println!("{picture}: {text}"),
            None => println!("{text}"),
        }
    }
    for hint in &verdict.hints {
        println!("hint: {}", visible(hint));
    }
    for Lack { text, weight } in verdict.lacks.iter().flatten() {
        match weight {
            Weight::ForALink => println!("for others: {text}"),
            Weight::ForTheList => println!("for the list: {text}"),
            Weight::Hint => println!("hint: {text}"),
        }
    }
    let problems = match verdict.problems.len() {
        0 => "no problems".to_owned(),
        1 => "1 problem".to_owned(),
        count => format!("{count} problems"),
    };
    println!(
        "{}: {} pictures, {problems}",
        visible(&verdict.plugin),
        verdict.pictures
    );
}

fn print_json(verdict: &Verdict) {
    let json = serde_json::to_string_pretty(verdict).expect("plain data always becomes JSON");
    println!("{json}");
}

fn catalog(args: &[&str]) -> ExitCode {
    let program = job::own_program();
    let print = |done: Result<Vec<String>, String>| {
        self::done(done.map(|lines| println!("{}", lines.join("\n"))))
    };
    match args {
        ["picture", plugin] => {
            print(publish::picture(&program, Path::new(plugin)).map(|it| vec![it]))
        }
        ["check", plugins, options @ ..] => {
            let (mut before, mut first) = (None, None);
            for option in options.chunks(2) {
                match option {
                    ["--before", file] => before = Some(Path::new(file)),
                    ["--first", file] => first = Some(Path::new(file)),
                    _ => return usage(),
                }
            }
            check_all(publish::check(&program, Path::new(plugins), before, first))
        }
        ["take", link, plugins] => {
            let fetch = Live::new(Reach::Home, TIME_LIMIT);
            print(publish::take(&program, link, Path::new(plugins), &fetch))
        }
        ["make", plugins, list, options @ ..] => {
            let (mut link, mut commit, mut withdrawn, mut first) = (None, None, None, None);
            for option in options.chunks(2) {
                match option {
                    ["--link", value] => link = Some(*value),
                    ["--commit", value] => commit = Some(*value),
                    ["--withdrawn", file] => withdrawn = Some(Path::new(file)),
                    ["--first", file] => first = Some(Path::new(file)),
                    _ => return usage(),
                }
            }
            let (Some(link), Some(commit)) = (link, commit) else {
                return usage();
            };
            let (plugins, list) = (Path::new(plugins), Path::new(list));
            print(publish::make(plugins, list, link, commit, withdrawn, first))
        }
        _ => usage(),
    }
}

fn check_all(report: Result<publish::Report, String>) -> ExitCode {
    let report = match report {
        Ok(report) => report,
        Err(error) => return fail(&error),
    };
    report.lines.iter().for_each(|line| println!("{line}"));
    match (&report.lines[..], &report.wrong[..]) {
        ([], []) => println!("nothing has changed"),
        (_, []) => println!("no problems"),
        (_, wrong) => return fail(&wrong.join("\n")),
    }
    ExitCode::SUCCESS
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
    memory::give_back();
    let (mut name, mut port) = (None, PORT);
    let (mut is_virtual, mut is_slow) = (false, false);
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match (*option, options.as_slice().first()) {
            ("--virtual", _) => {
                is_virtual = true;
                continue;
            }
            ("--slow", _) => {
                is_slow = true;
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
    done(match (is_virtual, is_slow) {
        (true, _) => run_virtual(folder, name, port, is_slow),
        (false, false) => on_board::run(folder, name, port),
        (false, true) => return usage(),
    })
}

/// Has a page for this computer, one port higher than the others, in place of the panel. `is_slow`:
/// it takes as long as a real one.
fn run_virtual(folder: &Path, name: Option<&str>, port: u16, is_slow: bool) -> Result<(), String> {
    let mut description = name.map_or(Ok(&known()[0]), board::named)?.clone();
    if !is_slow {
        description = hurried(description);
    }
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
        ..on_this_computer(description, Ok(display), None, port)
    };
    if board.listener.is_ok() {
        println!("The pages are at http://localhost:{port}");
    }
    board::run(folder, board, sender, messages).map(drop)
}

/// With everything that any computer has.
fn on_this_computer(
    description: Description,
    display: Result<Box<dyn Display>, Missing>,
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
        boot: board::boot(),
        alone: None,
        system: System::of_service(env::var_os("RUNTIME_DIRECTORY").as_deref()),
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
        let note = if *tested { "" } else { " (untested)" };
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
    use std::sync::mpsc::{Sender, channel};

    use inkberry_core::app::Event;
    use inkberry_core::panel::{Description, eeprom_number};

    use super::{Draw, on_this_computer};
    use crate::board::{self, Bench, End, Missing, SetLight};
    use crate::display::{Display, Wall};
    use crate::hw;
    use crate::job::own_program;
    use crate::problems::{Cause, Kind};
    use crate::run::Message;
    use crate::store::Store;
    use crate::system::is_tried;

    /// Shows the screens of a folder on the panel until a signal asks for a stop. If the panel is
    /// missing, only the pages are there until it comes.
    pub fn run(folder: &Path, name: Option<&str>, port: u16) -> Result<(), String> {
        let (sender, messages) = channel();
        let has_signal = board::stop_on_signals(sender.clone())?;
        let named = name.map(board::named).transpose()?;
        let board = match open(named, &sender) {
            Ok((description, display, light)) => {
                on_this_computer(description, Ok(display), light, port)
            }
            Err((chosen, cause)) => {
                let description = Store::open(folder).ok().and_then(|store| {
                    let has_phone = !store.phones().0.is_empty();
                    let chosen = chosen.map(|chosen| *chosen);
                    let last = store.panel();
                    board::without_panel(chosen, named, last.as_deref(), has_phone, is_tried())
                });
                let description = description.ok_or_else(|| cause.text.clone())?;
                let missing = Missing::new(cause, move || look(named), board::is_started_anew());
                on_this_computer(description, Err(missing), None, port)
            }
        };
        match board::run(folder, board, sender, messages)? {
            End::Stopped => Ok(()),
            End::Found => board::start_anew(&has_signal),
        }
    }

    type Opened = (Description, Box<dyn Display>, Option<SetLight>);

    /// A panel that is not recognised gets neither pins nor data. If only its parts cannot be opened,
    /// the error says which panel it is.
    fn open(
        named: Option<&Description>,
        sender: &Sender<Message>,
    ) -> Result<Opened, (Option<Box<Description>>, Cause)> {
        let description = board::choose(named, hw::eeprom()).map_err(|cause| (None, cause))?;
        let parts = || -> Result<(Wall, Option<SetLight>), String> {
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
            Ok((wall, light))
        };
        match parts() {
            Ok((wall, light)) => Ok((description, Box::new(wall), light)),
            Err(text) => Err((Some(Box::new(description)), Cause::new(Kind::Taken, text))),
        }
    }

    /// Whether `open` could work now.
    fn look(named: Option<&Description>) -> Result<(), Cause> {
        let description = board::choose(named, hw::eeprom())?;
        hw::are_free(&description.pins).map_err(|text| Cause::new(Kind::Taken, text))
    }

    /// Prints what the panel says about itself. This fails only if it says nothing: then it needs
    /// its name.
    pub fn find_panel() -> Result<(), String> {
        let eeprom = hw::eeprom()?;
        eeprom_number(&eeprom).ok_or("the EEPROM of the panel is empty")?;
        let found = board::recognise(&eeprom);
        println!(
            "{}",
            found.map_or_else(|cause| cause.text, |panel| panel.name)
        );
        Ok(())
    }

    /// Draws the test card and prints what a report needs.
    pub fn test_panel(draw: Draw, name: Option<&str>) -> Result<(), String> {
        let (sender, messages) = channel();
        board::stop_on_signals(sender)?;
        let named = name.map(board::named).transpose()?;
        let eeprom = hw::eeprom();
        let number = eeprom.as_ref().ok().and_then(eeprom_number);
        let description = board::choose(named, eeprom).map_err(|cause| cause.text)?;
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
        Err(format!(
            "{NO_PINS}; --virtual shows a panel in the browser instead"
        ))
    }

    pub fn find_panel() -> Result<(), String> {
        Err(NO_PINS.to_owned())
    }

    pub fn test_panel(_: Draw, _: Option<&str>) -> Result<(), String> {
        Err(NO_PINS.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{has_photos, is_link, plugins};

    #[test]
    fn a_link_is_told_from_a_folder() {
        for link in [
            "https://github.com@example.org/",
            "github.com/mila-example/rates",
            "www.gitlab.com/mila-example/rates",
            "git@codeberg.org:mila-example/rates.git",
        ] {
            assert!(is_link(link), "{link}");
        }
        for folder in ["weather", "./github.com/rates", "github.common/rates"] {
            assert!(!is_link(folder), "{folder}");
        }
    }

    /// The colours of a plugin without a script stay as they are, whatever its texts say.
    #[test]
    fn only_a_script_has_pictures() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/plugins");
        let data = [("it".to_owned(), "picture: class day".into())];
        let data = data.into_iter().collect();
        for (name, expected) in [("prices", false), ("house", true)] {
            let plugin = plugins::open(&format!("{folder}/{name}")).unwrap();
            assert_eq!(has_photos(&plugin.manifest, &data), expected, "{name}");
        }
    }
}
