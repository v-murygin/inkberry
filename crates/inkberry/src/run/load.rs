//! Runs the function `load` of a plugin until it has all of its answers, see `inkberry_core::load`.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use inkberry_core::app::Setup;
use inkberry_core::i18n::first_weekday;
use inkberry_core::load::{Answer, Asked, Body, Came, LoadRequest, MOST_REQUESTS, Secrets};
use inkberry_core::manifest::{Load, Manifest, SettingKind};
use inkberry_core::settings::Screen;
use jiff::Timestamp;
use serde_json::{Value, json};

use super::data::{MOST_VALUES, too_large};
use super::{READING, count_values};
use crate::fetch::exchange::{Exchange, LARGEST_ANSWER, Whom};
use crate::fetch::{ErrorKind, Fetch, FetchError, TIME_LIMIT, for_script, spellings, unfilled};
use crate::job::load::{Step, run};
use crate::job::{alone, units};
use crate::pictures::{Kept, Raw, names};
use crate::problems::{Cause, Kind};
use crate::web::live::lock;

/// For all requests of one `load` together.
const ALL_REQUESTS: Duration = Duration::from_secs(60);
/// How long the script may calculate, in all of its runs together.
const ALL_RUNS: Duration = Duration::from_secs(15);
/// Of all pictures as they come, in bytes: they are written to the card.
const LARGEST_PICTURES: u64 = 20 << 20;
/// Of all answers together, without pictures, in bytes. The script gets all of them at once.
const LARGEST_TOGETHER: usize = 4 << 20;

/// Where a script runs, and where its pictures lie.
#[derive(Clone)]
pub struct Workshop {
    /// Inkberry itself.
    pub program: PathBuf,
    /// That of the settings, with the files of calendars.
    pub folder: PathBuf,
    /// How many all pictures of a screen can have together.
    pub pixels: u64,
}

/// What a script has fetched.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub value: Value,
    /// Those that `value` names.
    pub pictures: Vec<Kept>,
}

/// Hears in lines what happens on the way, for the author of the plugin.
pub type Trace<'a> = &'a mut dyn FnMut(&str);

/// One source of a screen.
struct Work<'a> {
    load: &'a Load,
    whom: Whom,
    /// What the script gets as `ctx`.
    context: Value,
    secrets: Secrets,
    /// How many pixels all pictures of this source may have together.
    pixels: u64,
    now: Timestamp,
}

/// The source `name` of a screen.
pub fn load(
    fetch: &dyn Fetch,
    workshop: &Workshop,
    setup: &Setup,
    (screen, name): (&str, &str),
    now: Timestamp,
    trace: Trace,
) -> Result<Loaded, Cause> {
    let gone = || Cause::new(Kind::Plain, "its screen is not in the list");
    let (screen, manifest) = setup.screen(screen).ok_or_else(gone)?;
    let work = Work::new(workshop, setup, screen, manifest, name, now)?;
    work.go(fetch, workshop, trace).map_err(|cause| Cause {
        text: work.secrets.hide_parts(cause.text),
        ..cause
    })
}

impl<'a> Work<'a> {
    fn new(
        workshop: &Workshop,
        setup: &Setup,
        screen: &Screen,
        manifest: &'a Manifest,
        name: &str,
        now: Timestamp,
    ) -> Result<Work<'a>, Cause> {
        let locale = setup.settings.locale_of(screen, manifest);
        if let Some(key) = unfilled(manifest, name, screen, &locale) {
            let text = format!("setting `{key}` is empty");
            return Err(Cause::new(Kind::Setting, text));
        }
        let source = manifest.sources.iter().find(|its| its.name == name);
        let load = source.and_then(|source| source.load());
        let load =
            load.ok_or_else(|| Cause::new(Kind::Mistake, format!("no `load` for `{name}`")))?;

        let mut settings = manifest.settings_with(&screen.settings);
        for setting in &manifest.settings {
            match setting.kind {
                // Whom a calendar belongs to is nobody's business.
                SettingKind::Calendar => drop(settings.remove(&setting.key)),
                SettingKind::Secret => {
                    let secret = screen.secrets.get(&setting.key);
                    let secret = secret.map_or("", |secret| secret.reveal());
                    settings.insert(setting.key.clone(), secret.into());
                }
                _ => {}
            }
        }
        let panel = &setup.panel;
        let region = locale.region.as_deref();
        let context = json!({
            "source": name,
            "now": now,
            "settings": settings,
            "panel": {
                "width": panel.width,
                "height": panel.height,
                "color": panel.palette != inkberry_core::image::Palette::Mono,
                "language": locale.lang,
                "units": units(&locale),
                "region": region,
                "time_zone": setup.zone_of(screen, manifest).iana_name().unwrap_or("UTC"),
                "first_weekday": first_weekday(region).to_monday_one_offset(),
            },
        });
        Ok(Work {
            load,
            whom: for_script(manifest, screen),
            context,
            secrets: Secrets::of(screen, spellings),
            pixels: workshop.pixels / manifest.loads().count() as u64,
            now,
        })
    }

    fn go(&self, fetch: &dyn Fetch, workshop: &Workshop, trace: Trace) -> Result<Loaded, Cause> {
        // One at a time from the first answer on: they can take much memory. Before it, so that a site
        // that is not there holds up nobody.
        static LOADING: Mutex<()> = Mutex::new(());
        let mut loading = None;
        let mut end = Instant::now() + ALL_REQUESTS;
        let mut talk = Talk::default();
        let mut calculated = Duration::ZERO;
        loop {
            let request = LoadRequest {
                file: self.load.file.clone(),
                code: self.load.code.to_string(),
                now: self.now,
                context: self.context.clone(),
                answers: talk.answers.clone(),
                secrets: self.secrets.clone(),
                only_looks: false,
            };
            let bodies: Vec<_> = talk.bodies.iter().map(Vec::as_slice).collect();
            let (log, step) = {
                let _alone = alone();
                let begun = Instant::now();
                let reply = run(&workshop.program, &request, &bodies);
                calculated += begun.elapsed();
                reply
            };
            drop(request);
            let log: Vec<_> = log
                .into_iter()
                .map(|line| self.secrets.hide_parts(line))
                .collect();
            match step {
                Ok(Step::Asks(_)) if calculated > ALL_RUNS => {
                    let text = "`load` calculates for more than 15 s in all of its runs";
                    return Err(Cause::new(Kind::TookTooLong, text));
                }
                Ok(Step::Asks(asks)) => {
                    for asked in asks {
                        self.fetch(fetch, workshop, &mut talk, asked, end, trace)?;
                        // The others would wait just as long for a site that is not there. A script
                        // that goes on all the same asks for them again.
                        if let Some((_, Answer::Failed(_))) = talk.answers.last() {
                            break;
                        }
                        if loading.is_none() {
                            let begun = Instant::now();
                            // It guards no data, so nothing can be half done.
                            loading = Some(LOADING.lock().unwrap_or_else(PoisonError::into_inner));
                            end += begun.elapsed();
                        }
                    }
                }
                Ok(Step::Data(json)) => {
                    log.iter().for_each(|line| trace(line));
                    drop((bodies, talk.answers));
                    return self.finish(workshop, &json, talk.pictures);
                }
                Err(error) => {
                    log.iter().for_each(|line| trace(line));
                    let Cause { kind, text, .. } = Cause::from(&error);
                    // What the web did is more to the point than that the script minds it.
                    let kind = match kind {
                        Kind::Mistake => talk.trouble.unwrap_or(kind),
                        kind => kind,
                    };
                    return Err(Cause::new(kind, text));
                }
            }
        }
    }

    fn fetch(
        &self,
        fetch: &dyn Fetch,
        workshop: &Workshop,
        talk: &mut Talk,
        asked: Asked,
        end: Instant,
        trace: Trace,
    ) -> Result<(), Cause> {
        let mistake = |text: String| Cause::new(Kind::Mistake, text);
        if let Some(excess) = asked.excess() {
            return Err(mistake(excess.to_owned()));
        }
        if talk.answers.len() == MOST_REQUESTS {
            return Err(mistake(format!(
                "`load` sends more than {MOST_REQUESTS} requests"
            )));
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            let text = "all requests together take longer than 60 s";
            return Err(Cause::new(Kind::NoAnswer, text));
        }
        let not_saved = |error: std::io::Error| Cause::new(Kind::NoAnswer, error.to_string());
        let mut picture = Raw::new(&workshop.folder).map_err(not_saved)?;
        let exchange = Exchange {
            asked: &asked,
            whom: &self.whom,
            end: Instant::now() + left.min(TIME_LIMIT),
            largest: LARGEST_ANSWER,
        };
        let answer = match fetch.exchange(&exchange, &mut picture) {
            Ok(answered) => {
                if !(200..300).contains(&answered.status) {
                    let status = ErrorKind::Status(answered.status);
                    talk.trouble = Some(Cause::from(FetchError::new(status, "")).kind);
                }
                let (body, bytes) = match answered.body {
                    Some(bytes) => (Body::Bytes(bytes.len() as u32), bytes),
                    None => (Body::Picture(picture.name()), Vec::new()),
                };
                let length = match body {
                    Body::Bytes(length) => length.into(),
                    Body::Picture(_) => picture.bytes,
                };
                if matches!(body, Body::Picture(_)) {
                    talk.picture_bytes += length;
                }
                let whence = match answered.url.trim_end_matches('/') {
                    url if url == asked.url.trim_end_matches('/') => String::new(),
                    _ => format!("answered by {}, ", answered.url),
                };
                let came = Came {
                    status: answered.status,
                    url: answered.url,
                    headers: answered.headers,
                    body,
                };
                let kind = came.headers.iter().find(|(name, _)| name == "content-type");
                let kind = kind.map_or("no content-type", |(_, kind)| kind);
                self.tell(
                    trace,
                    &asked,
                    &format!("{whence}{}, {kind}, {length} bytes", came.status),
                );
                if let Body::Picture(name) = &came.body {
                    let has_it = talk.pictures.iter().any(|(its, _)| its == name);
                    if !has_it {
                        talk.pictures.push((name.clone(), picture));
                    }
                }
                talk.bodies.push(bytes);
                Answer::Came(came)
            }
            Err(error) => {
                self.tell(trace, &asked, &error.text);
                let cause = Cause::from(error.clone());
                // Only a person can help, so the script need not go on without this answer.
                if cause.stranger.is_some() {
                    return Err(cause);
                }
                talk.trouble = Some(cause.kind);
                talk.bodies.push(Vec::new());
                Answer::Failed(error.text)
            }
        };
        talk.answers.push((asked, answer));
        if talk.picture_bytes > LARGEST_PICTURES {
            return Err(mistake(
                "all pictures together are larger than 20 MB".to_owned(),
            ));
        }
        if talk.bodies.iter().map(Vec::len).sum::<usize>() > LARGEST_TOGETHER {
            return Err(mistake(
                "all answers together are larger than 4 MB".to_owned(),
            ));
        }
        Ok(())
    }

    fn tell(&self, trace: Trace, asked: &Asked, what: &str) {
        let line = format!("{} {}: {what}", asked.method, asked.url);
        trace(&self.secrets.hide(line));
    }

    fn finish(
        &self,
        workshop: &Workshop,
        json: &[u8],
        pictures: Vec<(String, Raw)>,
    ) -> Result<Loaded, Cause> {
        let unreadable = |text: String| Cause::new(Kind::Unreadable, text);
        let mut value = {
            let _alone = lock(&READING);
            if count_values(json) > MOST_VALUES {
                return Err(unreadable(too_large()));
            }
            let value = serde_json::from_slice(json);
            value.map_err(|error| {
                Cause::new(Kind::Mistake, format!("what `load` returned: {error}"))
            })?
        };
        self.secrets.hide_in(&mut value);
        let named: Vec<_> = names(&value).into_iter().map(str::to_owned).collect();
        let pictures = pictures.into_iter();
        let shown: Vec<_> = pictures.filter(|(name, _)| named.contains(name)).collect();
        let pixels = self.pixels / shown.len().max(1) as u64;
        let mut kept = Vec::new();
        for (_, raw) in shown {
            let _alone = alone();
            let picture = raw.shrink(&workshop.program, &workshop.folder, pixels);
            kept.push(picture.map_err(|refusal| unreadable(format!("a picture: {refusal}")))?);
        }
        Ok(Loaded {
            value,
            pictures: kept,
        })
    }
}

/// What a script has asked so far.
#[derive(Default)]
struct Talk {
    answers: Vec<(Asked, Answer)>,
    /// One for each of them, empty for those without.
    bodies: Vec<Vec<u8>>,
    pictures: Vec<(String, Raw)>,
    picture_bytes: u64,
    /// What was wrong with the last answer that was no success.
    trouble: Option<Kind>,
}
