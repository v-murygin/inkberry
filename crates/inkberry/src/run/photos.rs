//! The photos of the screens: their names for `App`, their files for jobs, and what phones change.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Cursor, ErrorKind, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use inkberry_core::Map;
use inkberry_core::app::{Effect, Event, Page, Setup};
use inkberry_core::data::{PhotoFacts, Shared};
use inkberry_core::job::JobError;
use inkberry_core::settings::Screen;

use super::{Asker, Loop, Message, Report, Word};
use crate::job;
use crate::photos::{Held, Photos, Refusal};
use crate::web::site::Answer;

/// By the screen's id, in the order of adding.
type Names = BTreeMap<String, Vec<String>>;

/// The screen of an upload, with its `drawn` and `answer`.
type Taking = (String, Option<Word>, Answer<Result<String, Refusal>>);

pub(super) struct Album {
    /// See `Outside::data`.
    folder: Option<PathBuf>,
    /// As they were at the last look.
    names: Names,
    /// The content of the last `Report::Due`.
    due: BTreeMap<String, String>,
    uploads: VecDeque<Upload>,
    /// Whose upload is being taken in.
    taking: Option<Taking>,
}

pub(super) struct Upload {
    pub screen: String,
    pub held: Held,
    pub drawn: Option<Word>,
    pub answer: Answer<Result<String, Refusal>>,
}

impl Album {
    pub fn new(folder: Option<PathBuf>) -> Album {
        Album {
            folder,
            names: Names::new(),
            due: BTreeMap::new(),
            uploads: VecDeque::new(),
            taking: None,
        }
    }

    fn of(&self, screen: &str) -> Result<Photos, String> {
        let folder = self
            .folder
            .as_ref()
            .ok_or("there is no folder for photos")?;
        Photos::new(folder, screen)
    }

    pub fn has(&self, screen: &str, name: &str) -> bool {
        self.place(screen, name).is_some()
    }

    fn place(&self, screen: &str, name: &str) -> Option<usize> {
        let mut names = self.names.get(screen)?.iter();
        names.position(|its| its == name)
    }
}

impl Loop {
    /// Reads the names again and tells everybody if there are others: what is on the card counts.
    pub(super) fn renew_photos(&mut self) -> Vec<Effect> {
        let names = self.photo_names();
        if names == self.album.names {
            return Vec::new();
        }
        self.album.names.clone_from(&names);
        (self.report)(Report::Photos(&names));
        self.decide(Event::Photos(names))
    }

    pub(super) fn report_due(&mut self) {
        let screens = self.album.names.keys();
        let due = screens.filter_map(|id| Some((id.clone(), self.app.photo(id)?.to_owned())));
        let due = due.collect();
        if self.album.due != due {
            self.album.due = due;
            (self.report)(Report::Due(&self.album.due));
        }
    }

    fn photo_names(&mut self) -> Names {
        let mut names = Names::new();
        let mut problems = Vec::new();
        for (screen, manifest) in self.app.setup().list() {
            if !manifest.uses.contains(&Shared::Photos) {
                continue;
            }
            let id = &screen.id;
            let found = match &self.album.folder {
                Some(_) => self.album.of(id).and_then(|photos| {
                    let names = photos.names();
                    names.map_err(|error| error.to_string())
                }),
                None => {
                    let plugin = self.plugins.get(&screen.plugin);
                    let pictures = plugin.into_iter().flat_map(|plugin| &plugin.pictures);
                    Ok(pictures.map(|(name, _)| name.clone()).collect())
                }
            };
            let found = found.unwrap_or_else(|error| {
                problems.push(format!("the photos of `{id}`: {error}"));
                self.album.names.get(id).cloned().unwrap_or_default()
            });
            names.insert(id.clone(), found);
        }
        for problem in problems {
            (self.report)(Report::Problem(problem));
        }
        names
    }

    /// What a page sees of a photo, and its file.
    pub(super) fn photo(
        &self,
        setup: &Setup,
        screen: &Screen,
        name: &str,
        state: &Map,
    ) -> io::Result<(PhotoFacts, Box<dyn Read + Send>)> {
        let gone = || io::Error::from(ErrorKind::NotFound);
        let place = self.album.place(&screen.id, name).ok_or_else(gone)?;
        let (size, file): (_, Box<dyn Read + Send>) = match &self.album.folder {
            Some(_) => {
                let photos = self.album.of(&screen.id).map_err(io::Error::other)?;
                (photos.size(name)?, Box::new(photos.open(name)?))
            }
            None => {
                let plugin = self.plugins.get(&screen.plugin);
                let picture = plugin.and_then(|plugin| plugin.picture(name));
                let (size, file) = picture.ok_or_else(gone)?;
                (size, Box::new(Cursor::new(file)))
            }
        };
        let panel = (setup.panel.width, setup.panel.height);
        let count = self.album.names[&screen.id].len();
        let facts = PhotoFacts::new(name, (place + 1, count), size, panel, state);
        Ok((facts, file))
    }

    /// The photo of a job for the panel cannot be opened. If somebody has deleted its file, the next
    /// one takes its place; otherwise it is a failure like others.
    pub(super) fn photo_failed(&mut self, page: &Page, name: &str, error: &io::Error) {
        self.is_busy = false;
        let effects = self.renew_photos();
        self.carry_out(effects);
        let is_there = page.screen().is_some_and(|id| self.album.has(id, name));
        let error = JobError::NotStarted(format!("its photo: {error}"));
        match is_there {
            true => self.failed(page, error),
            false => self.tell(Event::Job(Err(error))),
        }
    }

    pub(super) fn upload(&mut self, upload: Upload) {
        self.album.uploads.push_back(upload);
        self.go_on();
    }

    /// Takes in the next upload if nothing else is done.
    pub(super) fn next_upload(&mut self) {
        while !self.is_working
            && let Some(upload) = self.album.uploads.pop_front()
        {
            let photos = self.album.of(&upload.screen);
            let photos = photos.ok().filter(|_| self.shows_photos(&upload.screen));
            match photos {
                Some(photos) => self.take_in(photos, upload),
                None => (upload.answer)(Err(Refusal::Gone)),
            }
        }
    }

    fn shows_photos(&self, screen: &str) -> bool {
        let screen = self.app.setup().screen(screen);
        screen.is_some_and(|(_, manifest)| manifest.uses.contains(&Shared::Photos))
    }

    fn take_in(&mut self, photos: Photos, upload: Upload) {
        self.is_working = true;
        self.album.taking = Some((upload.screen, upload.drawn, upload.answer));
        let (program, held, now) = (self.program.clone(), upload.held, (self.clock)().wall);
        self.start(
            move |sender| {
                let take = AssertUnwindSafe(|| {
                    let _alone = job::alone();
                    photos.take(&program, held, now)
                });
                let taken = catch_unwind(take);
                let taken = taken.unwrap_or(Err(Refusal::Failed(JobError::Crashed)));
                let _ = sender.send(Message::Taken(taken));
            },
            |error| Message::Taken(Err(Refusal::Failed(JobError::Failed(error)))),
        );
    }

    pub(super) fn taken(&mut self, result: Result<String, Refusal>) {
        let effects = self.renew_photos();
        if let Some((screen, drawn, answer)) = self.album.taking.take() {
            // Its folder may have been removed in this moment.
            let is_there = self.shows_photos(&screen);
            let drawn = drawn.filter(|_| is_there && result.is_ok());
            self.askers.extend(drawn.map(Asker::Program));
            answer(if is_there { result } else { Err(Refusal::Gone) });
        }
        self.carry_out(effects);
    }

    pub(super) fn remove_photo(
        &mut self,
        screen: &str,
        name: &str,
        drawn: Option<Word>,
        answer: Answer<Result<(), String>>,
    ) {
        let removed = self.album.of(screen).and_then(|photos| {
            let removed = photos.remove(name);
            removed.map_err(|error| error.to_string())
        });
        let effects = self.renew_photos();
        let drawn = drawn.filter(|_| removed.is_ok());
        self.askers.extend(drawn.map(Asker::Program));
        answer(removed);
        self.carry_out(effects);
    }
}
