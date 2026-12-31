//! Keeps the list of plugins in `catalog/`. `tools/catalog` runs it, from the top of the repository.

use std::path::Path;
use std::process::ExitCode;

use inkberry::fetch::{Live, Reach, TIME_LIMIT};
use inkberry::job::own_program;
use inkberry::others::publish::{Clone, add, check, newer};

const USAGE: &str = "usage: tools/catalog add LINK          adds a plugin, or its new version
       tools/catalog check             looks at the whole list
       tools/catalog check --before F  looks only at what is not in the older list F
       tools/catalog look              names what has a new version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // It draws with itself, like the program.
    if let ["job" | "photo-job"] = args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        return inkberry::cli::run(&args);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let catalog = Path::new("catalog");
    let fetch = Live::new(Reach::Home, TIME_LIMIT);
    let git = Clone(|repo| format!("https://{}/{}", repo.host.name(), repo.path));
    let look_at = |before: Option<&str>| {
        let before = before.map(Path::new);
        match &check(&own_program(), catalog, before, &fetch, &git)[..] {
            [] => Ok(vec!["the list is good".to_owned()]),
            wrong => Err(wrong.join("\n")),
        }
    };
    let done = match args[..] {
        ["add", link] => {
            let taken = Path::new("target/catalog");
            add(&own_program(), link, catalog, taken, &fetch)
        }
        ["check"] => look_at(None),
        ["check", "--before", before] => look_at(Some(before)),
        ["look"] => newer(catalog, &fetch).map(|lines| match lines.is_empty() {
            true => vec!["nothing is new".to_owned()],
            false => lines,
        }),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(lines) => {
            println!("{}", lines.join("\n"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
