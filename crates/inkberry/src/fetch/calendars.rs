//! Loads the calendars of the user, wherever their events come from.

use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use inkberry_core::data::{CalendarEvent, Calendars};
use inkberry_core::settings::{Account, Calendar, Settings, Source};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::holidays::{self, Known};
use super::ical::{self, Broken, Fault, LARGEST, Trial, unanswered};
use super::{Fetch, FetchError, caldav};

/// What loading a calendar needs beside its source.
pub struct Around<'a> {
    pub fetch: &'a dyn Fetch,
    pub accounts: &'a [Account],
    /// The folder of the settings.
    pub data: &'a Path,
    pub lang: &'a str,
    pub place: &'a TimeZone,
    pub now: Timestamp,
    pub kept: &'a Known,
}

/// Where the file of a calendar lies.
pub fn path(data: &Path, file: &str) -> PathBuf {
    data.join("calendars").join(file)
}

/// Deletes the files that `old` has and `new` has no more.
pub fn forget_files(data: &Path, old: &Settings, new: &Settings) -> io::Result<()> {
    let is_gone = |file: &&String| !files(new).any(|its| its == *file);
    for file in files(old).filter(is_gone) {
        remove(data, file)?;
    }
    Ok(())
}

/// Deletes what was uploaded and never saved.
pub fn tidy_up(data: &Path, settings: &Settings) -> io::Result<()> {
    let entries = match data.join("calendars").read_dir() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let name = entry?.file_name();
        if !files(settings).any(|file| name == **file) {
            remove(data, &name.to_string_lossy())?;
        }
    }
    Ok(())
}

pub fn remove(data: &Path, file: &str) -> io::Result<()> {
    match std::fs::remove_file(path(data, file)) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn files(settings: &Settings) -> impl Iterator<Item = &String> {
    let calendars = settings.calendars.iter();
    calendars.filter_map(|calendar| match &calendar.source {
        Source::File(file) => Some(file),
        _ => None,
    })
}

/// Loads one calendar after another and says what went wrong with which, by its name. None if
/// nothing came at all.
pub fn load_all(
    around: &Around,
    calendars: &[Calendar],
) -> (Option<Calendars>, Vec<(String, Broken)>) {
    let mut problems = Vec::new();
    let mut found = Vec::new();
    for Calendar { name, source } in calendars {
        let events = match around.load(source, name) {
            Ok((_, events)) => Some(events),
            Err(broken) => {
                problems.push((name.clone(), broken));
                None
            }
        };
        found.push((name.clone(), events));
    }
    let is_any_there = problems.len() < calendars.len();
    let calendars = is_any_there.then(|| Calendars::new(found));
    (calendars, problems)
}

/// Loads a calendar once, before it is saved or to see whether it opens.
pub fn try_one(around: &Around, source: &Source) -> Result<Trial, Fault> {
    let (feed, events) = around.load(source, "").map_err(|(fault, _)| fault)?;
    let last = match events.is_empty() {
        true => ical::last_day(&feed, around.place, around.now),
        false => None,
    };
    Ok(Trial {
        name: ical::name(&feed),
        events,
        last,
    })
}

impl Around<'_> {
    /// Its feed, which is empty if it has none, and its coming events.
    fn load(&self, source: &Source, name: &str) -> Result<(Vec<u8>, Vec<CalendarEvent>), Broken> {
        let Around {
            fetch, place, now, ..
        } = *self;
        let (feed, whence) = match source {
            Source::Link(link) => {
                let request = ical::request(link).map_err(|text| (Fault::NoAnswer, text))?;
                let feed = fetch.fetch(&request).map_err(|error| {
                    // Only for an account somebody can agree to a certificate.
                    let stranger = None;
                    unanswered(FetchError { stranger, ..error })
                })?;
                (feed, request.sites[0].host.clone())
            }
            Source::Account(its) => {
                let account = self.accounts.iter().find(|account| account.id == its.id);
                let gone = || (Fault::NotFound, "its account is gone".to_owned());
                let account = account.ok_or_else(gone)?;
                let feed = caldav::feed(fetch, account, &its.address, place, now)?;
                if feed.is_empty() {
                    return Ok((feed, Vec::new()));
                }
                (feed, "the account".to_owned())
            }
            Source::File(file) => (self.read(file)?, "the file".to_owned()),
            Source::Holidays(its) => {
                let events = holidays::coming(self, its, name)?;
                return Ok((Vec::new(), events));
            }
        };
        let events = ical::understood(&feed, &whence, name, place, now)?;
        Ok((feed, events))
    }

    fn read(&self, file: &str) -> Result<Vec<u8>, Broken> {
        let mut feed = Vec::new();
        let most = LARGEST as u64 + 1;
        let read = File::open(path(self.data, file))
            .and_then(|file| file.take(most).read_to_end(&mut feed));
        match read {
            Ok(_) => Ok(feed),
            Err(error) => Err((Fault::NotFound, format!("the file: {error}"))),
        }
    }
}
