//! What is wrong now, for the page Problems.

use inkberry_core::Map;
use inkberry_core::app::{Feed, Setup, feeds};
use inkberry_core::change::offered;
use inkberry_core::data::Shared;
use inkberry_core::job::JobError;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::Screen;
use jiff::Timestamp;

use crate::fetch::ical::{Broken, Fault};
use crate::fetch::{ErrorKind, FetchError, Site, for_source, open_meteo, unfilled};
use crate::plugins::cut;

/// What a problem is about. There is at most one problem for each.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    /// The settings file.
    Settings,
    /// The file with the states of the screens.
    States,
    /// A copied plugin that was refused, by its folder.
    Plugin(String),
    /// By its id.
    Screen(String),
    Data(Feed),
    /// One of the user's calendars, by its name.
    Calendar(String),
    Panel,
    /// It is not set.
    Clock,
    /// The time comes from a phone.
    PhoneClock,
    Network,
    Saving,
}

/// What has happened. Together with the topic it gives the sentence that a page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    TookTooLong,
    TooMuchMemory,
    Stopped,
    /// In the plugin's script or template.
    Mistake,
    /// A setting that a source needs is empty, or a value does not fit.
    Setting,
    /// The folder of a plugin cannot be used.
    Refused,
    /// A plugin with a script, but this program runs none.
    NeedsScripts,
    /// A plugin by somebody else with a script, and nothing shuts it in.
    NotConfined,
    /// The makers of Inkberry advise against the plugin. It goes on.
    Withdrawn,
    /// The site no longer has the data.
    Gone,
    /// The site does not let us have them.
    Forbidden,
    /// Not what was expected, or too large.
    Unreadable,
    NoAnswer,
    /// The topic says it all.
    Plain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cause {
    pub kind: Kind,
    /// In English, for the plugin's author.
    pub text: String,
}

/// The most letters of a cause: a script can throw any text, and every page gets all problems.
const LONGEST_CAUSE: usize = 500;

impl Cause {
    pub fn new(kind: Kind, text: impl Into<String>) -> Cause {
        let text = cut(&text.into(), LONGEST_CAUSE);
        Cause { kind, text }
    }
}

impl From<&JobError> for Cause {
    fn from(error: &JobError) -> Cause {
        let kind = match error {
            JobError::TimedOut => Kind::TookTooLong,
            JobError::TooMuchMemory => Kind::TooMuchMemory,
            JobError::Crashed => Kind::Stopped,
            JobError::Failed(_) => Kind::Mistake,
            JobError::NotConfined => Kind::NotConfined,
            JobError::NotStarted(_) => Kind::Stopped,
        };
        Cause::new(kind, error.to_string())
    }
}

impl From<FetchError> for Cause {
    fn from(error: FetchError) -> Cause {
        let kind = match error.kind {
            ErrorKind::Status(404 | 410) => Kind::Gone,
            ErrorKind::Status(401 | 403) => Kind::Forbidden,
            ErrorKind::OtherType | ErrorKind::OtherSite | ErrorKind::TooLarge => Kind::Unreadable,
            ErrorKind::Status(_)
            | ErrorKind::BeforeTheEnd
            | ErrorKind::TooSlow
            | ErrorKind::NotSaved
            | ErrorKind::NoAnswer => Kind::NoAnswer,
        };
        Cause::new(kind, error.text)
    }
}

impl From<Broken> for Cause {
    fn from((fault, text): Broken) -> Cause {
        let kind = match fault {
            Fault::NotFound => Kind::Gone,
            Fault::Forbidden => Kind::Forbidden,
            Fault::WebPage | Fault::NotACalendar | Fault::TooLarge => Kind::Unreadable,
            Fault::NoAnswer | Fault::Status(_) => Kind::NoAnswer,
        };
        Cause::new(kind, text)
    }
}

/// What a person can do about a problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// Shows this screen now.
    Show(String),
    /// Opens the settings of this screen.
    Settings(String),
    /// Opens the page of this calendar.
    Calendar(String),
    CheckAgain,
    /// Opens the page about this plugin by somebody else.
    Origin(String),
    /// Reads the folders of the plugins again.
    ReadAgain,
    DrawAgain,
    /// Takes the time from the phone.
    TakeTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub topic: Topic,
    pub cause: Cause,
    /// None: the clock was not set.
    pub since: Option<Timestamp>,
    /// When those data were fetched that are still there, for `Topic::Data`.
    pub kept: Option<Timestamp>,
}

/// Takes over what `Report::Trouble` says. A problem that stays keeps its first time.
pub fn note(
    problems: &mut Vec<Problem>,
    topic: Topic,
    cause: Option<Cause>,
    kept: Option<Timestamp>,
    now: Option<Timestamp>,
) {
    let known = problems.iter().position(|problem| problem.topic == topic);
    let Some(cause) = cause else {
        known.map(|place| problems.remove(place));
        return;
    };
    let since = known.map_or(now, |place| problems[place].since);
    let problem = Problem {
        topic,
        cause,
        since,
        kept,
    };
    match known {
        Some(place) => problems[place] = problem,
        None => problems.push(problem),
    }
}

/// The ids of the screens that it marks. None of them: it belongs to the panel or to the catalogue.
pub fn touches(problem: &Problem, setup: &Setup) -> Vec<String> {
    let settings = &setup.settings;
    let is_touched = |screen: &&Screen| {
        let manifest = setup.plugins.get(&screen.plugin);
        match &problem.topic {
            Topic::Screen(id) => screen.id == *id,
            // A folder with the name of a built-in plugin is refused, but that plugin goes on.
            Topic::Plugin(id) => {
                let is_gone = manifest.is_none() || problem.cause.kind == Kind::Withdrawn;
                is_gone && screen.plugin == *id
            }
            Topic::Data(feed) => manifest.is_some_and(|manifest| {
                let feeds = feeds(settings, screen, manifest);
                feeds.iter().any(|(its, _)| its == feed)
            }),
            Topic::Calendar(name) => {
                manifest.is_some_and(|manifest| shows_calendar(screen, manifest, name))
            }
            _ => false,
        }
    };
    let screens = settings.screens.iter().filter(is_touched);
    screens.map(|screen| screen.id.clone()).collect()
}

/// A setting without a name means all calendars.
pub(crate) fn shows_calendar(screen: &Screen, manifest: &Manifest, name: &str) -> bool {
    let settings = manifest.calendars(&screen.settings);
    let has_it = |names: &Vec<String>| names.is_empty() || names.iter().any(|its| its == name);
    let is_chosen = settings.is_empty() || settings.iter().any(|(_, names)| has_it(names));
    manifest.uses.contains(&Shared::Calendars) && is_chosen
}

/// The one thing to do about it, if there is one.
pub fn remedy(problem: &Problem, setup: &Setup) -> Option<Remedy> {
    let kind = problem.cause.kind;
    Some(match &problem.topic {
        Topic::Screen(id) if kind == Kind::Setting => Remedy::Settings(id.clone()),
        Topic::Screen(_) if kind == Kind::NotConfined => return None,
        Topic::Screen(id) => Remedy::Show(id.clone()),
        Topic::Data(_) if kind == Kind::Setting => {
            Remedy::Settings(touches(problem, setup).into_iter().next()?)
        }
        Topic::Data(_) | Topic::Network | Topic::Saving => Remedy::CheckAgain,
        Topic::Calendar(name) => Remedy::Calendar(name.clone()),
        Topic::Plugin(id) if kind == Kind::Withdrawn => Remedy::Origin(id.clone()),
        Topic::Plugin(_) if kind == Kind::NeedsScripts => return None,
        Topic::Plugin(_) => Remedy::ReadAgain,
        Topic::Panel => Remedy::DrawAgain,
        Topic::Clock | Topic::PhoneClock => Remedy::TakeTime,
        Topic::Settings | Topic::States => return None,
    })
}

/// The first setting of a screen with a value that it cannot have. Only those count that the
/// person can change.
pub(crate) fn misfit(setup: &Setup, screen: &str) -> Option<(String, Cause)> {
    let (screen, manifest) = setup.screen(screen)?;
    offered(manifest, &setup.panel).find_map(|setting| {
        let value = screen.settings.get(&setting.key)?;
        let alone = Map::from_iter([(setting.key.clone(), value.clone())]);
        let reason = manifest.misfits(&alone).pop()?;
        Some((setting.key.clone(), Cause::new(Kind::Setting, reason)))
    })
}

/// The plugin's setting that a problem of the kind `Setting` is about. None: the place.
pub(crate) fn setting(problem: &Problem, setup: &Setup) -> Option<(String, String)> {
    let (screen, key) = match &problem.topic {
        Topic::Screen(screen) => (screen, misfit(setup, screen)?.0),
        Topic::Data(Feed::Source { screen, name }) => {
            let (its, manifest) = setup.screen(screen)?;
            let locale = setup.settings.locale_of(its, manifest);
            (screen, unfilled(manifest, name, &its.settings, &locale)?)
        }
        _ => return None,
    };
    let (screen, _) = setup.screen(screen)?;
    Some((screen.plugin.clone(), key))
}

/// Whether nothing comes from the internet: the list needs something from there, and nobody has
/// answered to any of it.
pub fn is_offline(problems: &[Problem], setup: &Setup) -> bool {
    let screens = setup.settings.screens.iter();
    let screens = screens.filter_map(|screen| setup.screen(&screen.id));
    let feeds = screens.flat_map(|(screen, manifest)| feeds(&setup.settings, screen, manifest));
    let topics = feeds.flat_map(|(feed, _)| match feed {
        Feed::Calendars => {
            let calendars = setup.settings.calendars.iter();
            calendars
                .map(|its| Topic::Calendar(its.name.clone()))
                .collect()
        }
        feed => vec![Topic::Data(feed)],
    });
    // Without encryption it is a device at home.
    let is_far = |topic: &Topic| url(topic, setup).is_some_and(|url| url.starts_with("https:"));
    let mut far = topics.filter(is_far).peekable();
    let is_silent = |topic: Topic| {
        let mut problems = problems.iter();
        problems.any(|its| its.topic == topic && its.cause.kind == Kind::NoAnswer)
    };
    far.peek().is_some() && far.all(is_silent)
}

/// The site that was asked. The rest of its address can hold a secret.
pub(crate) fn host(problem: &Problem, setup: &Setup) -> Option<String> {
    Some(Site::of(&url(&problem.topic, setup)?).ok()?.host)
}

/// The address of these data. None: there are none, or it lacks a setting.
fn url(topic: &Topic, setup: &Setup) -> Option<String> {
    Some(match topic {
        Topic::Data(Feed::Weather(screen)) => {
            let screen = screen.as_ref().and_then(|id| setup.screen(id));
            let place = match screen {
                Some((screen, _)) => setup.settings.place_of(screen),
                None => setup.settings.place.as_ref(),
            };
            open_meteo::request(place?).url
        }
        Topic::Data(Feed::Source { screen, name }) => {
            let (screen, manifest) = setup.screen(screen)?;
            let locale = setup.settings.locale_of(screen, manifest);
            for_source(manifest, name, &screen.settings, &locale)
                .ok()?
                .url
        }
        Topic::Calendar(name) => {
            let mut calendars = setup.settings.calendars.iter();
            let calendar = calendars.find(|calendar| calendar.name == *name)?;
            calendar.link.url().to_owned()
        }
        _ => return None,
    })
}
