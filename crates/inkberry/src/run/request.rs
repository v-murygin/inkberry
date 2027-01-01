//! Adds files, data and texts to what `App` asks for.

use std::borrow::Cow;
use std::io;
use std::time::Duration;

use inkberry_core::Map;
use inkberry_core::app::{Job, Meaning, Now, Page, Setup, Tile};
use inkberry_core::data::{Place, Sample, Shared};
use inkberry_core::i18n::Locale;
use inkberry_core::job::{JobRequest, Output, Part, Surface};
use inkberry_core::manifest::{Manifest, SettingKind};
use inkberry_core::settings::{Screen, Settings, look};

use super::data::Data;
use super::{Door, Loop, json};
use crate::job::{Fetched, Shown};
use crate::languages::layers;
use crate::plugins::{
    LONGEST_NAME, PHOTOS, Plugin, action_label, cut, home_data, notice_data, own_text, photo_look,
    read_sample, sample_data, sample_request, sample_shown, sample_state, tidy,
};
use crate::problems::{Kind, Topic};
use crate::themes;
use crate::web::live::lock;

/// What a job gets.
pub(crate) type Request = (JobRequest, Option<Shown>);

/// Of the first sample of a plugin. Its place and time are its own. `colors` are those of the panel for
/// photos.
pub(crate) fn of_sample(
    setup: &Setup,
    plugin: &Plugin,
    colors: &[[u8; 3]],
    check: bool,
) -> Result<Request, String> {
    let plugin = &*plugin.whole()?;
    let (name, json) = plugin.samples.first().ok_or("the plugin has no samples")?;
    let sample = read_sample(name, json)?;
    let (settings, panel) = (&setup.settings, &setup.panel);
    let screen = Screen::default();
    let look = look(&screen, &plugin.manifest, &themes::names());
    let size = (panel.width, panel.height);
    let request = sample_request(
        plugin,
        &sample,
        look,
        settings.language(),
        size,
        panel.palette,
    );
    let shown = sample_shown(plugin, &request, colors);
    let request = JobRequest {
        locale: Locale {
            time_zone: sample.time_zone,
            place: request.locale.place,
            ..settings.locale()
        },
        line: Vec::new(), // no button does anything here
        check,
        ..request
    };
    Ok((request, shown))
}

impl Loop {
    /// For the panel. It fails only if the photo cannot be opened.
    pub(super) fn request(&mut self, job: Job) -> io::Result<Request> {
        match job.page.screen() {
            Some(_) => self.screen_request(self.app.setup(), &self.data, job),
            None => Ok((self.own_request(job), None)),
        }
    }

    /// Of a screen in the list of `setup`.
    pub(super) fn screen_request(
        &self,
        setup: &Setup,
        data: &Data,
        job: Job,
    ) -> io::Result<Request> {
        let screen = setup.screen(job.page.name());
        let (screen, manifest) = screen.expect("jobs are for the list");
        let theme = look(screen, manifest, &themes::names());
        let of_screen = data.of(setup, screen, manifest, job.now);
        let data_from = data.old_since(&setup.settings, screen, manifest, job.now);
        let photo = job.photo.as_ref();
        let photo = photo.map(|name| self.photo(setup, screen, name, &job.state));
        let photo = photo.transpose()?;
        let plugin = &self.plugins[&screen.plugin];
        let is_other = setup.settings.language() != self.app.setup().settings.language();
        let plugin = match is_other {
            true => plugin.whole().map_err(io::Error::other)?,
            false => Cow::Borrowed(&**plugin),
        };
        let request = self.fill(setup, &plugin, theme, job);
        let mut request = JobRequest {
            data: of_screen,
            data_from,
            locale: Locale {
                place: place(&setup.settings, screen, manifest),
                ..setup.settings.locale_of(screen, manifest)
            },
            ..request
        };
        let photo = photo.map(|(facts, file)| {
            request.data.insert(PHOTOS.to_owned(), json(&facts));
            file
        });
        let pictures = data.pictures_of(&screen.id).into_iter();
        let pictures: Vec<_> = pictures
            .map(|kept| Fetched {
                bytes: kept.bytes,
                file: Box::new(kept.open()),
                name: kept.name,
            })
            .collect();
        let shown = (photo.is_some() || !pictures.is_empty()).then(|| Shown {
            look: photo_look(manifest, &request, &self.colors),
            photo,
            pictures,
        });
        Ok((request, shown))
    }

    /// Of the first sample of a plugin, which need not be in the list.
    pub(super) fn of_sample(&self, setup: &Setup, plugin: &str) -> Result<Request, String> {
        let plugin = self.plugins.get(plugin).ok_or("there is no such plugin")?;
        of_sample(setup, plugin, &self.colors, self.check)
    }

    /// Of a screen in the list of `setup`, with the data, place and time of a sample: of that whose
    /// settings are most like its own.
    pub(super) fn like_sample(&self, setup: &Setup, screen: &str) -> Result<Request, String> {
        let (its, manifest) = setup.screen(screen).ok_or("there is no such screen")?;
        let own = manifest.settings_with(&its.settings);
        let plugin = &*self.plugins[&its.plugin].whole()?;
        let mut best: Option<(usize, Sample)> = None;
        for (name, json) in &plugin.samples {
            let sample = read_sample(name, json)?;
            let settings = manifest.settings_with(&sample.settings);
            let same = own.iter().filter(|(key, value)| settings[*key] == **value);
            let same = same.count();
            if best.as_ref().is_none_or(|(most, _)| same > *most) {
                best = Some((same, sample));
            }
        }
        let (_, sample) = best.ok_or("the plugin has no samples")?;

        let mut setup = setup.clone();
        let screens = &mut setup.settings.screens;
        let its = screens.iter_mut().find(|its| its.id == screen);
        let its = its.expect("it was found above");
        its.place = None;
        // Its events are in its own calendars.
        let settings = manifest.settings.iter();
        for setting in settings.filter(|its| its.kind == SettingKind::Calendar) {
            let value = sample.settings.get(&setting.key).cloned();
            its.settings.remove(&setting.key);
            its.settings
                .extend(value.map(|value| (setting.key.clone(), value)));
        }
        setup.settings.place = None;
        setup.settings.time_zone = Some(sample.time_zone.clone());
        let now = Now {
            steady: Duration::ZERO,
            wall: Some(sample.now),
        };
        let job = self.app.draft(setup.clone(), screen, now);
        let job = job.expect("the screen is in the list, and there is a time");
        let job = Job {
            state: sample_state(&sample, setup.settings.language()),
            photo: None,
            ..job
        };
        let request = self.screen_request(&setup, &Data::default(), job);
        let (request, _) = request.map_err(|error| error.to_string())?;
        let request = JobRequest {
            data: sample_data(
                plugin,
                &sample,
                setup.settings.language(),
                (setup.panel.width, setup.panel.height),
            ),
            ..request
        };
        let shown = sample_shown(plugin, &request, &self.colors);
        Ok((request, shown))
    }

    /// Of Home or a notice.
    fn own_request(&mut self, job: Job) -> JobRequest {
        let door = self.door(&job);
        let setup = self.app.setup();
        let plugin = self.plugin(&job.page);
        let plugin = plugin.expect("a job is for a screen, Home or a notice");
        let data = match job.page {
            Page::Notice(notice) => {
                let is_new = setup.settings.lang.is_none();
                notice_data(notice, &door, self.broken().as_deref(), is_new)
            }
            _ => home_data(&door, setup.panel.buttons.first().map(String::as_str)),
        };
        let parts = job.tiles.iter();
        let parts = parts.filter_map(|tile| self.part(tile, &job)).collect();
        let theme = setup.own_look(&themes::names());
        JobRequest {
            data,
            parts,
            ..self.fill(setup, plugin, theme, job)
        }
    }

    /// What all pages have in common.
    fn fill(&self, setup: &Setup, plugin: &Plugin, theme: &str, job: Job) -> JobRequest {
        let Setup {
            settings, panel, ..
        } = setup;
        let line = job.line.iter().map(|label| {
            let text = self.label(setup, &label.meaning, plugin, job.view.as_deref());
            (label.button.clone(), text)
        });
        let screen = job.page.screen().and_then(|id| setup.screen(id));
        JobRequest {
            plugin: plugin.text(settings.language(), theme),
            title: match screen {
                Some((screen, _)) => screen_title(setup, screen, plugin),
                None => plugin.name(settings.language()),
            },
            theme: theme.to_owned(),
            locale: settings.locale(),
            surface: Surface {
                width: panel.width,
                height: panel.height,
                palette: panel.palette,
            },
            edge: panel.edge,
            line: line.collect(),
            event: job.event,
            now: job.now,
            view: job.view,
            page: job.page_number,
            settings: job.settings,
            state: job.state,
            data: Map::new(),
            data_from: None,
            parts: Vec::new(),
            output: Output::Frame,
            check: self.check,
        }
    }

    /// With the code for a picture of Home or a notice.
    fn door(&mut self, job: &Job) -> Door {
        self.address = (self.find_address)();
        let lasts = matches!(job.page, Page::Notice(_));
        let now = (self.clock)().steady;
        Door {
            address: self.address.clone(),
            name: self.host.clone(),
            code: lock(&self.auth).code(now, job.new_code, lasts),
        }
    }

    fn part(&self, tile: &Tile, job: &Job) -> Option<Part> {
        let setup = self.app.setup();
        let (screen, manifest) = setup.screen(&tile.screen)?;
        let plugin = &self.plugins[&screen.plugin];
        let zone = setup.settings.locale_of(screen, manifest).time_zone;
        let own_zone = (zone != setup.settings.locale().time_zone).then_some(zone);
        let state = self.app.state(&screen.id)?;
        let mut data = self.data.of(setup, screen, manifest, job.now);
        if let Some(name) = self.app.photo(&screen.id)
            && let Ok((facts, _)) = self.photo(setup, screen, name, state)
        {
            data.insert(PHOTOS.to_owned(), json(&facts));
        }
        Some(Part {
            title: screen_title(setup, screen, plugin),
            button: tile.button.clone(),
            presses: tile.presses,
            summary: plugin.summary.clone(),
            texts: layers(&plugin.texts, setup.settings.language()),
            settings: manifest.settings_with(&screen.settings),
            state: state.clone(),
            data,
            time_zone: own_zone,
            imperial: screen.imperial,
            place: place(&setup.settings, screen, manifest),
        })
    }

    /// The title of the first screen that fails, or its id if its plugin is not there.
    fn broken(&self) -> Option<String> {
        let setup = self.app.setup();
        setup.settings.screens.iter().find_map(|screen| {
            let topic = Topic::Screen(screen.id.clone());
            match self.plugins.get(&screen.plugin) {
                None => Some(screen.id.clone()),
                Some(plugin) => {
                    let kind = self.troubles.get(&topic);
                    let fails = kind.is_some_and(|kind| *kind != Kind::Setting);
                    fails.then(|| screen_title(setup, screen, plugin))
                }
            }
        })
    }

    /// Empty for a button that does nothing.
    pub(super) fn label(
        &self,
        setup: &Setup,
        meaning: &Meaning,
        plugin: &Plugin,
        view: Option<&str>,
    ) -> String {
        let lang = setup.settings.language();
        match meaning {
            Meaning::Next => own_text("buttons.next", lang),
            Meaning::Refresh => own_text("buttons.refresh", lang),
            Meaning::Action(number) => {
                let action = plugin.manifest.actions.get(number - 1);
                action.map_or_else(String::new, |action| {
                    action_label(plugin, action, view, lang)
                })
            }
            Meaning::Screen(id) => setup.screen(id).map_or_else(String::new, |(screen, _)| {
                screen_title(setup, screen, &self.plugins[&screen.plugin])
            }),
            Meaning::Home | Meaning::Nothing => String::new(),
        }
    }

    /// The files of a page.
    pub(super) fn plugin(&self, page: &Page) -> Option<&Plugin> {
        match page.screen() {
            Some(id) => {
                let (screen, _) = self.app.setup().screen(id)?;
                Some(self.plugins.get(&screen.plugin)?)
            }
            None => self.own.iter().find(|own| own.manifest.id == page.name()),
        }
    }
}

/// The place that a plugin may know: only that of one that has named it, or the weather there.
fn place(settings: &Settings, screen: &Screen, manifest: &Manifest) -> Option<Place> {
    let is_known = |uses: &Shared| matches!(uses, Shared::Place | Shared::Weather);
    let place = settings.place_of(screen);
    place
        .filter(|_| manifest.uses.iter().any(is_known))
        .cloned()
}

/// Its own name; else that of the plugin, with its place if it has one of its own, or with its
/// number in the list if several screens would have the same. Names that somebody has written into
/// the settings file can have any length.
pub(crate) fn screen_title(setup: &Setup, screen: &Screen, plugin: &Plugin) -> String {
    let own_name = |screen: &Screen| tidy(screen.name.as_ref()?);
    if let Some(name) = own_name(screen) {
        return cut(&name, LONGEST_NAME);
    }
    let town = |screen: &Screen| {
        let name = &screen.place.as_ref()?.name;
        let town = name.split(',').next()?.trim();
        Some(cut(town, LONGEST_NAME))
    };
    let name = plugin.name(setup.settings.language());
    let title = match town(screen) {
        Some(town) => format!("{name}, {town}"),
        None => name,
    };
    let screens = &setup.settings.screens;
    let namesakes = screens.iter().filter(|other| {
        other.plugin == screen.plugin && own_name(other).is_none() && town(other) == town(screen)
    });
    match screens.iter().position(|other| other.id == screen.id) {
        Some(place) if namesakes.count() > 1 => format!("{title} {}", place + 1),
        _ => title,
    }
}
