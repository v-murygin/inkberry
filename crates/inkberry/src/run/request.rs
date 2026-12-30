//! Adds files, data and texts to what `App` asks for.

use inkberry_core::Map;
use inkberry_core::app::{Job, Meaning, Page, Setup, Tile};
use inkberry_core::i18n::Locale;
use inkberry_core::job::{JobRequest, Output, Part, Surface};
use inkberry_core::settings::{Screen, look};

use super::data::Data;
use super::{Door, Loop};
use crate::languages::layers;
use crate::plugins::{
    LONGEST_NAME, Plugin, action_label, cut, home_data, notice_data, own_text, read_sample,
    sample_request, tidy,
};
use crate::problems::{Kind, Topic};
use crate::themes;
use crate::web::live::lock;

impl Loop {
    /// For the panel.
    pub(super) fn request(&mut self, job: Job) -> JobRequest {
        match job.page.screen() {
            Some(_) => self.screen_request(self.app.setup(), &self.data, job),
            None => self.own_request(job),
        }
    }

    /// Of a screen in the list of `setup`.
    pub(super) fn screen_request(&self, setup: &Setup, data: &Data, job: Job) -> JobRequest {
        let screen = setup.screen(job.page.name());
        let (screen, manifest) = screen.expect("jobs are for the list");
        let theme = look(screen, manifest, &themes::names());
        let of_screen = data.of(setup, screen, manifest, job.now);
        let data_from = data.old_since(&setup.settings, screen, manifest, job.now);
        let request = self.fill(setup, &self.plugins[&screen.plugin], theme, job);
        JobRequest {
            data: of_screen,
            data_from,
            locale: setup.settings.locale_of(screen, manifest),
            ..request
        }
    }

    /// Of the first sample of a plugin, which need not be in the list. Its place and time are its
    /// own.
    pub(super) fn of_sample(&self, setup: &Setup, plugin: &str) -> Result<JobRequest, String> {
        let plugin = self.plugins.get(plugin).ok_or("there is no such plugin")?;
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
        Ok(JobRequest {
            locale: Locale {
                time_zone: sample.time_zone,
                ..settings.locale()
            },
            line: Vec::new(), // no button does anything here
            check: self.check,
            ..request
        })
    }

    /// Of Home or a notice.
    fn own_request(&mut self, job: Job) -> JobRequest {
        let door = self.door(&job);
        let setup = self.app.setup();
        let plugin = self.plugin(&job.page);
        let plugin = plugin.expect("a job is for a screen, Home or a notice");
        let data = match job.page {
            Page::Notice(notice) => {
                let lang = setup.settings.lang.as_deref();
                notice_data(notice, &door, self.broken().as_deref(), lang)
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
        JobRequest {
            plugin: plugin.text(settings.language(), theme),
            theme: theme.to_owned(),
            locale: settings.locale(),
            surface: Surface {
                width: panel.width,
                height: panel.height,
                palette: panel.palette,
            },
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
        Some(Part {
            title: screen_title(setup, screen, plugin),
            button: tile.button.clone(),
            presses: tile.presses,
            summary: plugin.summary.clone(),
            texts: layers(&plugin.texts, setup.settings.language()),
            settings: manifest.settings_with(&screen.settings),
            state: self.app.state(&screen.id)?.clone(),
            data: self.data.of(setup, screen, manifest, job.now),
            time_zone: own_zone,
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
                self.plugins.get(&screen.plugin)
            }
            None => self.own.iter().find(|own| own.manifest.id == page.name()),
        }
    }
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
