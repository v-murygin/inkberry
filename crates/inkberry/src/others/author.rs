//! `inkberry check LINK`, and what authors and the keepers of the list read: in English, on a terminal.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use inkberry_core::app::Now;
use inkberry_core::data::Shared;
use inkberry_core::rights::{Asks, Rights};
use jiff::Timestamp;

use super::{Around, Fault, List, News, Staged, Wanted, check};
use crate::check::{self as pictures, Verdict};
use crate::cli::print_lines;
use crate::fetch::{Fetch, Live, Reach, TIME_LIMIT};
use crate::job::confine::CONFINES;
use crate::job::own_program;
use crate::plugins::visible;
use crate::release::own_version;
use crate::web::auth::{hex, random};

/// A plugin behind a link.
pub struct Checked {
    pub verdict: Verdict,
    /// What it may do.
    pub may: Vec<String>,
    /// Its script would run here with nothing to shut it in, so there are no pictures.
    pub is_left_out: bool,
}

/// Prints what it finds, and gives the code to end with.
pub fn check_link(link: &str, for_others: bool) -> ExitCode {
    let fetch = Live::new(Reach::Home, TIME_LIMIT);
    let plugins = match look_at(link, for_others, &own_program(), &fetch) {
        Ok(plugins) => plugins,
        Err(fault) => {
            eprintln!("{}", say(&fault));
            return ExitCode::FAILURE;
        }
    };
    for plugin in &plugins {
        for line in &plugin.may {
            println!("{}: {line}", visible(&plugin.verdict.plugin));
        }
        if plugin.is_left_out {
            println!("its pictures are left out: nothing shuts its script in on this computer");
        }
        print_lines(&plugin.verdict);
    }
    match plugins.iter().all(|plugin| plugin.verdict.ok) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

/// Gets the plugins behind a link as a board would, and checks them like a folder. `program` draws.
pub fn look_at(
    link: &str,
    for_others: bool,
    program: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<Checked>, Fault> {
    let link = Wanted::Link(link.to_owned());
    with(link, List::default(), fetch, |staged| {
        let plugins = staged.offers.iter().map(|offer| {
            let plugin = match &offer.plugin {
                Ok(plugin) => plugin,
                Err(fault) => {
                    let problem = pictures::Problem {
                        picture: None,
                        text: say(fault),
                    };
                    let place = offer.source.from.to_string();
                    return Checked {
                        verdict: Verdict::new(&place, 0, vec![problem], Vec::new()),
                        may: Vec::new(),
                        is_left_out: false,
                    };
                }
            };
            let is_left_out = plugin.manifest.has_code() && !CONFINES;
            let verdict = pictures::check(program, plugin, !is_left_out);
            Checked {
                verdict: match for_others {
                    true => verdict.with_lacks(plugin, &offer.folder),
                    false => verdict,
                },
                may: rights(&Rights::of(&plugin.manifest)),
                is_left_out,
            }
        });
        plugins.collect()
    })
}

/// Gets what is wanted into a folder of its own, does something with it, and deletes it.
pub(super) fn with<T>(
    wanted: Wanted,
    list: List,
    fetch: &dyn Fetch,
    go: impl FnOnce(&Staged) -> T,
) -> Result<T, Fault> {
    let folder = std::env::temp_dir().join(format!("inkberry-{}", hex(&random::<8>())));
    let around = Around {
        plugins: &folder,
        installed: &BTreeMap::new(),
        news: &News {
            list,
            ..News::default()
        },
        program: own_version(),
        lang: "en",
        now: Now {
            steady: Duration::ZERO,
            wall: Some(Timestamp::now()),
        },
        fetch,
        draw: &|_| Ok(None), // `check` draws all of its pictures
    };
    let done = check(wanted, &around).map(|staged| go(&staged));
    let _ = fs::remove_dir_all(&folder); // it is in the folder for temporary files
    done
}

/// What a plugin may do, one line for each thing.
pub fn rights(rights: &Rights) -> Vec<String> {
    let sites = rights.sites.iter().map(|asks| {
        let Asks { whom, .. } = asks;
        format!("asks {whom} {}", details(asks))
    });
    let home = rights.home.iter().map(|asks| match &asks.host_from {
        Some(key) => format!(
            "asks the address that a person enters as `{key}` {}",
            details(asks)
        ),
        None => format!("asks a device at home, {}, {}", asks.whom, details(asks)),
    });
    let uses = rights.uses.iter().map(|shared| match shared {
        Shared::Calendars => "reads the calendars".to_owned(),
        Shared::Place => "knows the place of the panel".to_owned(),
        Shared::Weather => "knows the place of the panel and its weather".to_owned(),
        Shared::Air => "knows the air at this place".to_owned(),
        Shared::Photos => "shows photos that people add to it".to_owned(),
    });
    let rest = [
        (rights.writes, "keeps what people write"),
        (rights.script, "has a script"),
        (rights.is_none(), "only draws, and asks nobody"),
    ];
    let rest = rest.into_iter().filter(|(is_so, _)| *is_so);
    let rest = rest.map(|(_, line)| line.to_owned());
    sites.chain(home).chain(uses).chain(rest).collect()
}

/// How often, and what the other side gets.
fn details(asks: &Asks) -> String {
    let settings = asks.settings.iter();
    let settings = settings.filter(|key| asks.host_from.as_ref() != Some(key));
    let mut gets: Vec<_> = settings.map(|key| format!("`{key}`")).collect();
    gets.extend(asks.language.then(|| "the language".to_owned()));
    gets.extend(asks.units.then(|| "the units".to_owned()));
    gets.extend(
        asks.by_script
            .then(|| "all else that its script knows".to_owned()),
    );
    let every = match asks.every_minutes {
        60 => "every hour".to_owned(),
        minutes if minutes.is_multiple_of(60) => format!("every {} hours", minutes / 60),
        1 => "every minute".to_owned(),
        minutes => format!("every {minutes} minutes"),
    };
    match gets.is_empty() {
        true => every,
        false => format!("{every}, with {}", gets.join(", ")),
    }
}

/// A fault in one sentence. Those that only the pages know have none.
pub fn say(fault: &Fault) -> String {
    match fault {
        Fault::NoAddress => "this is no link".to_owned(),
        Fault::Incomplete { host } => {
            format!("this link leads to {host}, but not to a repository there")
        }
        Fault::OtherHost => "only links to GitHub, GitLab and Codeberg can be read".to_owned(),
        Fault::OneState => {
            "this link leads to a single file or state: take that of the plugin's page".to_owned()
        }
        Fault::NoPage { host } => {
            format!("{host} has no such page, or it is private: a board cannot sign in")
        }
        Fault::NoPlugin { .. } => {
            "there is no plugin.toml behind this link, or it lies more than 3 folders deep"
                .to_owned()
        }
        Fault::NotWhole => "the archive did not arrive whole".to_owned(),
        Fault::TooLarge { name, most } => {
            format!("{name}: more than {} MB, or too many files", most >> 20)
        }
        Fault::TooMany { most } => {
            format!("more than {most} plugins, or 4 MB of them: take the link of one folder")
        }
        Fault::Mistake { text, .. } | Fault::NotDrawn(text) | Fault::Failed(text) => visible(text),
        Fault::Newer { name, needs } => match needs {
            Some(needs) => format!("“{}” needs Inkberry {needs}", visible(name)),
            None => format!("“{}” needs a newer Inkberry", visible(name)),
        },
        Fault::BuiltIn { id } => format!("`{id}` is the name of a built-in plugin"),
        Fault::NeedsScripts => "it has a script, and this program runs none".to_owned(),
        Fault::Full => "it has more files or bytes than all plugins together may have".to_owned(),
        Fault::NoNetwork => "there is no internet".to_owned(),
        Fault::Pause { host, .. } => format!("{host} asks for a pause: too many questions"),
        Fault::NoAnswer { host } => format!("{host} does not answer"),
        Fault::TooSlow => "the internet is too slow for this".to_owned(),
        Fault::Withdrawn(_) => "the list itself advises against it, in `withdrawn`".to_owned(),
        Fault::Differs => "the files are not those of the entry in the list".to_owned(),
        Fault::CardFull => "the disk is full".to_owned(),
        fault => format!("{fault:?}"),
    }
}
