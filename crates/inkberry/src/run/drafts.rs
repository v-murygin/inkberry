//! Pictures for phones: tiles and previews. They are made while no job for the panel waits.

use std::collections::{BTreeMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use inkberry_core::app::{Feed, Setup, feeds, lacks_data, missing, same_data};
use inkberry_core::data::Shared;
use inkberry_core::image::{Edge, Frame};
use inkberry_core::input::{Entry, enter};
use inkberry_core::job::{JobReply, JobRequest, PluginEvent};
use inkberry_core::schedule::Step;
use inkberry_core::settings::Settings;
use jiff::Timestamp;

use super::data::{Data, step};
use super::request::Request;
use super::{Delivery, Draft, Loop, Message, NO_CLOCK, Subject, json, reason, supply_one};
use crate::display;
use crate::fetch::unfilled;
use crate::job::{self, Shown};
use crate::problems::{Cause, Kind};
use crate::web::site::Answer;

/// How many can wait. A page with more screens asks again.
const MOST: usize = 12;
/// So many pictures are kept: those of a full list, and those of some plugins in all looks.
const KEPT: usize = 24;

#[derive(Default)]
pub(super) struct Drafts {
    waiting: VecDeque<Waiting>,
    /// Those whose data a thread is fetching, by a number of their own.
    fetching: BTreeMap<u64, Draft>,
    last: u64,
    drawing: Option<Drawing>,
    /// The oldest first.
    tiles: VecDeque<Tile>,
}

impl Drafts {
    /// It takes the place of the older one of its screen: that has the time or the data of before, and
    /// nobody asks for it again.
    pub fn keep(&mut self, tile: Tile) {
        self.tiles.retain(|other| {
            other.print != tile.print && (tile.screen.is_none() || other.screen != tile.screen)
        });
        self.tiles.push_back(tile);
        if self.tiles.len() > KEPT {
            self.tiles.pop_front();
        }
    }

    #[cfg(test)]
    pub fn prints(&self) -> Vec<u64> {
        self.tiles.iter().map(|tile| tile.print).collect()
    }
}

struct Waiting {
    draft: Draft,
    fetched: Option<Fetched>,
}

impl Draft {
    /// The one in the list whose tile it is.
    fn screen(&self) -> Option<String> {
        match (&self.of, &self.settings) {
            (Subject::Screen(screen), None) => Some(screen.clone()),
            _ => None,
        }
    }

    /// The photo whose place it tries. While somebody moves one, many of them come.
    fn moves(&self) -> Option<(&Subject, &str)> {
        match &self.entry {
            Some(Entry::Fit { photo, .. }) => Some((&self.of, photo)),
            _ => None,
        }
    }
}

/// What was fetched for a draft.
struct Fetched {
    /// How many `Setup`s there had been.
    setups: u64,
    data: Data,
    /// The reasons for what has not arrived.
    failed: BTreeMap<Feed, String>,
}

/// The draft of the job that runs.
struct Drawing {
    screen: Option<String>,
    answer: Answer<Result<Vec<u8>, String>>,
    /// The `fingerprint` of its picture if that is worth keeping.
    print: Option<u64>,
}

pub(super) struct Tile {
    /// The one in the list that it shows. None for a draft of something else.
    pub screen: Option<String>,
    /// See `fingerprint`.
    pub print: u64,
    /// A file, or no bytes if there is nothing to show.
    pub png: Vec<u8>,
}

/// What a draft needs next.
enum Need {
    Data(Box<Setup>, Vec<Feed>),
    Job(Box<Ready>),
}

struct Ready {
    request: Request,
    /// None for a sample, whose time stands still.
    step: Option<Step>,
    /// Whether it is what the screen would show. Another photo or a text that is not sent would
    /// push out the tiles.
    is_tile: bool,
}

impl Loop {
    pub(super) fn draft(&mut self, draft: Draft) {
        // Only the last place of a photo is of interest.
        let is_older = |its: &Waiting| {
            its.draft
                .moves()
                .is_some_and(|its| Some(its) == draft.moves())
        };
        if let Some(older) = self.drafts.waiting.iter().position(is_older)
            && let Some(older) = self.drafts.waiting.remove(older)
        {
            (older.draft.answer)(Err("another place is asked for".to_owned()));
        }
        if self.drafts.waiting.len() + self.drafts.fetching.len() >= MOST {
            return (draft.answer)(Err("too many pictures are waiting".to_owned()));
        }
        self.look_at(Waiting {
            draft,
            fetched: None,
        });
    }

    /// Starts the drafts that wait, until one of them has a job. The places of photos come last.
    pub(super) fn next_draft(&mut self) {
        let next = |waiting: &mut VecDeque<Waiting>| {
            let other = waiting.iter().position(|its| its.draft.moves().is_none());
            waiting.remove(other.unwrap_or(0))
        };
        while !self.is_working
            && let Some(waiting) = next(&mut self.drafts.waiting)
        {
            self.look_at(waiting);
        }
    }

    /// Answers a draft or does the next thing for it.
    fn look_at(&mut self, waiting: Waiting) {
        // It reads the samples of strangers, and the panel must go on whatever is in them.
        let need = catch_unwind(AssertUnwindSafe(|| self.need(&waiting)));
        match need.unwrap_or_else(|panic| Err(reason(panic))) {
            Err(error) => (waiting.draft.answer)(Err(error)),
            Ok(Need::Data(setup, feeds)) => self.fetch_for(waiting.draft, *setup, feeds),
            Ok(Need::Job(ready)) => {
                let print = fingerprint(&ready.request.0, ready.step);
                match self.drafts.tiles.iter().find(|tile| tile.print == print) {
                    Some(tile) => (waiting.draft.answer)(Ok(tile.png.clone())),
                    None if self.is_working => self.drafts.waiting.push_back(waiting),
                    None => {
                        self.drafts.drawing = Some(Drawing {
                            screen: waiting.draft.screen(),
                            answer: waiting.draft.answer,
                            print: ready.is_tile.then_some(print),
                        });
                        self.start_draft(ready.request);
                    }
                }
            }
        }
    }

    fn need(&mut self, waiting: &Waiting) -> Result<Need, String> {
        let now = (self.clock)();
        let Draft {
            settings,
            of,
            photo,
            entry,
            ..
        } = &waiting.draft;
        let setup = with(self.app.setup(), settings.as_deref());
        let of_sample = |request| {
            Need::Job(Box::new(Ready {
                request,
                step: None,
                is_tile: true,
            }))
        };
        let screen = match of {
            Subject::Screen(screen) => screen,
            Subject::Look(screen) => return self.like_sample(&setup, screen).map(of_sample),
            Subject::Sample(plugin) => {
                return self.of_sample(&setup, plugin).map(of_sample);
            }
        };
        let (its, manifest) = setup.screen(screen).ok_or("there is no such screen")?;
        let has_samples = !self.plugins[&its.plugin].samples.is_empty();
        let locale = setup.settings.locale_of(its, manifest);
        let mut sources = manifest.sources.iter();
        let lacks_setting =
            sources.any(|source| unfilled(manifest, &source.name, its, &locale).is_some());
        if has_samples && (lacks_setting || missing(&setup.settings, its, manifest).any()) {
            return self.like_sample(&setup, screen).map(of_sample);
        }
        let job = self.app.draft(setup.clone(), screen, now);
        let own = job.ok_or(NO_CLOCK)?;
        let mut job = own.clone();
        if photo.is_some() {
            job.photo.clone_from(photo);
        }
        if has_samples && job.photo.is_none() && manifest.uses.contains(&Shared::Photos) {
            return self.like_sample(&setup, screen).map(of_sample);
        }
        if let Some(entry) = entry {
            let entered = enter(
                &mut job.state,
                manifest,
                &job.settings,
                entry.clone(),
                job.now,
            );
            entered.map_err(|refusal| format!("the entry was refused: {refusal:?}"))?;
        }

        let fetched = waiting.fetched.as_ref();
        let fetched = fetched.filter(|fetched| fetched.setups == self.setups);
        let (mut data, mut failed) = fetched.map_or_else(Default::default, |fetched| {
            (fetched.data.clone(), fetched.failed.clone())
        });
        let feeds = feeds(&setup.settings, its, manifest).into_iter();
        let feeds: Vec<_> = feeds.map(|(feed, _)| feed).collect();
        let mut missing = Vec::new();
        for feed in &feeds {
            let is_same = same_data(feed, self.app.setup(), &setup);
            if is_same && self.app.has_data(feed) {
                data.copy(feed, &self.data);
                failed.remove(feed);
            } else if data.has(feed) || failed.contains_key(feed) {
                continue;
            } else if let Some(reason) = self.missing.get(feed).filter(|_| is_same) {
                // What fails for the panel would fail here too, after a long wait.
                failed.insert(feed.clone(), reason.clone());
            } else {
                missing.push(feed.clone());
            }
        }
        if lacks_data(&feeds, |feed| failed.contains_key(feed)) {
            let reasons: Vec<_> = failed.into_values().collect();
            return Err(reasons.join("; "));
        }
        if !missing.is_empty() {
            return Ok(Need::Data(Box::new(setup), missing));
        }
        let step = step(&setup, its, manifest, job.now);
        let is_tile = job == own;
        let request = self.screen_request(&setup, &data, job);
        Ok(Need::Job(Box::new(Ready {
            request: request.map_err(|error| format!("its photo: {error}"))?,
            step: Some(step),
            is_tile,
        })))
    }

    fn fetch_for(&mut self, draft: Draft, setup: Setup, feeds: Vec<Feed>) {
        self.drafts.last += 1;
        let (id, setups) = (self.drafts.last, self.setups);
        self.drafts.fetching.insert(id, draft);
        let (supply, now) = (self.supply.clone(), (self.clock)().wall);
        let fetched = move |deliveries| Message::Supplied {
            draft: id,
            setup: setups,
            deliveries,
        };
        let same = feeds.clone();
        self.start(
            move |sender| {
                let fetch = |feed| {
                    let delivery = supply_one(&supply, &feed, &setup, now);
                    (feed, delivery)
                };
                let _ = sender.send(fetched(feeds.into_iter().map(fetch).collect()));
            },
            move |error| {
                let failed = |feed| {
                    let cause = Cause::new(Kind::NoAnswer, error.clone());
                    let delivery = Delivery::of(&feed, Err(cause));
                    (feed, delivery)
                };
                fetched(same.into_iter().map(failed).collect())
            },
        );
    }

    /// The fetches for a draft have ended.
    pub(super) fn supplied(&mut self, id: u64, setups: u64, deliveries: Vec<(Feed, Delivery)>) {
        let Some(draft) = self.drafts.fetching.remove(&id) else {
            return;
        };
        let now = (self.clock)().wall;
        let mut fetched = Fetched {
            setups,
            data: Data::default(),
            failed: BTreeMap::new(),
        };
        for (feed, delivery) in deliveries {
            let Delivery {
                value,
                pictures,
                problems,
            } = delivery;
            let kept = value.map(|value| fetched.data.keep_with(&feed, value, pictures, now));
            let reasons = match kept {
                Some(Ok(())) => continue,
                Some(Err(cause)) => vec![cause.text],
                None => self.reasons(&feed, &problems),
            };
            fetched.failed.insert(feed, reasons.join("; "));
        }
        self.look_at(Waiting {
            draft,
            fetched: Some(fetched),
        });
    }

    fn start_draft(&mut self, (request, shown): Request) {
        self.is_working = true;
        let program = self.program.clone();
        self.start(
            move |sender| {
                let result = catch_unwind(AssertUnwindSafe(|| draw(&program, &request, shown)));
                let result = result.unwrap_or_else(|panic| Err(reason(panic)));
                let _ = sender.send(Message::Drafted(result));
            },
            |error| Message::Drafted(Err(error)),
        );
    }

    /// The job for a draft has ended.
    pub(super) fn drafted(&mut self, result: Result<Vec<u8>, String>) {
        let Some(drawing) = self.drafts.drawing.take() else {
            return;
        };
        let Drawing {
            screen,
            answer,
            print,
        } = drawing;
        if let Some(print) = print
            && let Ok(png) = &result
        {
            let png = png.clone();
            self.drafts.keep(Tile { screen, print, png });
        }
        answer(result);
    }
}

/// The setup with other settings, which can turn the panel and put it behind another mat.
fn with(setup: &Setup, settings: Option<&Settings>) -> Setup {
    let mut setup = setup.clone();
    if let Some(settings) = settings {
        let (width, height) = setup.panel.whole();
        let (width, height) = setup.settings.rotation.size(width, height);
        (setup.panel.width, setup.panel.height) = settings.rotation.size(width, height);
        setup.panel.edge = Edge::default();
        setup.panel = setup.panel.with_margins(&settings.margins);
        setup.settings = settings.clone();
    }
    setup
}

fn draw(program: &Path, request: &JobRequest, shown: Option<Shown>) -> Result<Vec<u8>, String> {
    let _alone = job::alone();
    let (reply, pixels) = job::run(program, request, shown).map_err(|error| error.to_string())?;
    Ok(png(&reply, pixels, request))
}

/// No bytes if there is nothing to show.
pub(crate) fn png(reply: &JobReply, pixels: Vec<u8>, request: &JobRequest) -> Vec<u8> {
    if pixels.is_empty() {
        return pixels;
    }
    display::png(&Frame {
        width: reply.width,
        height: reply.height,
        palette: request.surface.palette,
        pixels,
    })
}

/// Two requests have the same one if their pictures are the same as far as anybody can tell: time
/// counts only from step to step.
pub(super) fn fingerprint(request: &JobRequest, step: Option<Step>) -> u64 {
    let request = JobRequest {
        now: Timestamp::UNIX_EPOCH,
        event: PluginEvent::Draw,
        ..request.clone()
    };
    let mut hasher = DefaultHasher::new();
    (step, json(&request).to_string()).hash(&mut hasher);
    hasher.finish()
}
