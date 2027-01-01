//! The settings of the whole device, and the problems.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use inkberry_core::app::Meaning;
use inkberry_core::buttons::{Press, meaning};
use inkberry_core::change::Change;
use inkberry_core::data::Place;
use inkberry_core::image::Edge;
use inkberry_core::settings::{Role, Screen, Settings, Turn};
use jiff::civil::{Date, time};
use minijinja::{Value, context};
use serde_json::json;

use super::form::{self, degrees, role};
use super::{Visit, languages, sky};
use crate::fetch::escape_all;
use crate::languages::formats;
use crate::plugins::{action_label, own_text, title};
use crate::problems::touches;
use crate::release::{PROJECT, Version};
use crate::system::{Progress, Wish};
use crate::web::auth::Phone;

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    (
        "settings.html",
        include_str!("../../../pages/settings.html"),
    ),
    (
        "problems.html",
        include_str!("../../../pages/problems.html"),
    ),
    ("phones.html", include_str!("../../../pages/phones.html")),
    ("buttons.html", include_str!("../../../pages/buttons.html")),
    ("place.html", include_str!("../../../pages/place.html")),
    (
        "language.html",
        include_str!("../../../pages/language.html"),
    ),
    ("frame.html", include_str!("../../../pages/frame.html")),
    ("about.html", include_str!("../../../pages/about.html")),
    ("doing.html", include_str!("../../../pages/doing.html")),
];

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How many pictures stand in one row.
const MOST_PROBLEMS: usize = 3;
const MOST_DEVICES: usize = 4;
/// How long a restart of the board takes, in seconds. During an update a page without script looks as
/// often.
const RESTART: u32 = 120;
const OFL: &str = "OFL-1.1";
/// What the program has from others, with licence and address. Without a licence it belongs to
/// everybody. `tools/release` has the same list, and the licences themselves.
const PARTS: [(&str, &str, &str); 17] = [
    ("Inter", OFL, "https://rsms.me/inter/"),
    ("Rubik", OFL, "https://github.com/googlefonts/rubik"),
    ("Bitter", OFL, "https://github.com/solmatas/BitterPro"),
    (
        "Sofia Sans Extra Condensed",
        OFL,
        "https://github.com/lettersoup/Sofia-Sans",
    ),
    ("Noto Sans SC", OFL, "https://github.com/notofonts/noto-cjk"),
    ("Onest", OFL, "https://github.com/googlefonts/onest"),
    (
        "Sofia Sans",
        OFL,
        "https://github.com/lettersoup/Sofia-Sans",
    ),
    ("inky", "MIT", "https://github.com/pimoroni/inky"),
    (
        "Waveshare e-Paper",
        "MIT",
        "https://github.com/waveshareteam/e-Paper",
    ),
    (
        "Waveshare e-Paper E",
        "Apache-2.0",
        "https://github.com/waveshareteam",
    ),
    (
        "epaper-dithering",
        "MIT",
        "https://github.com/OpenDisplay/epaper-dithering",
    ),
    (
        "esp32-photoframe",
        "MIT",
        "https://github.com/aitjcize/esp32-photoframe",
    ),
    ("Zig", "MIT", "https://ziglang.org/"),
    ("Unicode CLDR", "Unicode-3.0", "https://cldr.unicode.org/"),
    (
        "IANA time zone database",
        "",
        "https://www.iana.org/time-zones",
    ),
    (
        "Grand Prismatic Spring",
        "",
        "https://www.flickr.com/photos/yellowstonenps/55461797223/",
    ),
    (
        "Hot Air Balloon Jubilee Festival",
        "",
        "https://www.loc.gov/item/2010640756/",
    ),
];

/// The page at `visit.path`, if it is one of these.
pub(super) fn page(visit: &Visit) -> Option<String> {
    if let "settings" | "settings/about" = &*visit.path
        && let Some((wish, reload)) = visit.under_way()
    {
        let page = match wish {
            Wish::Update => "/settings/about",
            Wish::Off | Wish::Restart => "/settings",
        };
        let reload = reload.map(|seconds| format!("{seconds};url={page}"));
        return Some(visit.render("doing.html", context! { wish => wish.name(), reload }));
    }
    let (name, values) = match &*visit.path {
        "settings" => ("settings.html", visit.present_settings()),
        "settings/problems" => ("problems.html", visit.all_problems()),
        "settings/phones" => ("phones.html", visit.devices()),
        "settings/buttons" => ("buttons.html", visit.button_rows()),
        "settings/place" => ("place.html", visit.places()),
        "settings/language" => ("language.html", visit.tongues()),
        "settings/panel" => ("frame.html", visit.frame()),
        "settings/about" => return Some(visit.about(PROJECT)),
        _ => return None,
    };
    Some(visit.render(name, values))
}

impl Visit {
    fn settings(&self) -> &Settings {
        &self.state.setup.settings
    }

    fn progress(&self) -> Option<Progress> {
        self.state.system.as_ref()?.progress(self.now.steady)
    }

    /// What the board is at, in place of the settings, and after how many seconds a page without script
    /// looks again.
    pub(crate) fn under_way(&self) -> Option<(Wish, Option<u32>)> {
        match self.progress()? {
            Progress::Waiting(wish) => Some((wish, Some(2))),
            // The board does not come back, and what the phone shows has to stay.
            Progress::Doing(Wish::Off) => Some((Wish::Off, None)),
            Progress::Doing(wish) => Some((wish, Some(RESTART))),
            _ => None,
        }
    }

    /// The part about the board: why it has not done what somebody wanted. None: there is no such
    /// part.
    fn board(&self) -> Option<Value> {
        self.state.system.as_ref()?;
        let progress = self.progress();
        let command = progress.and_then(command);
        Some(context! { command, is_early => progress == Some(Progress::Early) })
    }

    /// Why the board has not done what somebody wanted, in a sentence or two.
    pub(in crate::web) fn undone(&self) -> Option<String> {
        let progress = self.progress()?;
        if let Some(command) = command(progress) {
            let command = json!({ "command": format!("`{command}`") });
            let text = self.text_with("settings.board.failed", command);
            return Some(format!("{text}."));
        }
        match ending(progress) {
            Some(ending) => Some(self.text(&format!("settings.board.update.{ending}"))),
            None => (progress == Progress::Early).then(|| self.text("settings.board.early")),
        }
    }

    /// What each row says and shows.
    fn present_settings(&self) -> Value {
        let settings = self.settings();
        let (plugins, panel) = self.problems();
        let mut ids: Vec<String> = Vec::new();
        for problem in &self.state.problems {
            for id in touches(problem, &self.state.setup) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        let mut names: Vec<_> = ids.iter().map(|id| self.quoted(&self.title(id))).collect();
        let mut prints: Vec<_> = ids.iter().map(|id| self.print(id)).collect();
        if !panel.is_empty() {
            names.push(self.text("settings.list.itself"));
            prints.push(context! { is_panel => true });
        }
        let has_more = names.len() > MOST_PROBLEMS;
        names.truncate(MOST_PROBLEMS);
        prints.truncate(MOST_PROBLEMS);
        let first = plugins.iter().chain(&panel).next();

        let time = self.now.wall;
        let time = time.map(|time| self.state.setup.zone().to_datetime(time));
        let mut langs = languages().into_iter();
        let lang = langs.find(|(lang, _)| *lang == settings.language());
        context! {
            problems => context! {
                count => plugins.len() + panel.len(),
                title => first.map(|its| its.get_attr("title").unwrap_or_default()),
                names => self.list(names),
                has_more,
                prints,
            },
            count => self.phones.len(),
            devices => self.phones.iter().take(MOST_DEVICES).map(is_computer).collect::<Vec<_>>(),
            buttons => &self.status.buttons,
            place => settings.place.as_ref().map(|place| &place.name),
            // A name that somebody has written into the file can have its country behind it.
            town => settings.place.as_ref().and_then(|place| place.name.split(',').next()),
            time => time.map(|time| self.time_of_day(time.time())),
            sky => time.map(|time| sky(time.hour())),
            language => lang.map(|(_, name)| name),
            imperial => settings.imperial,
            twelve_hours => settings.twelve_hours,
            turn => degrees(settings.rotation),
            is_tall => is_tall(settings.rotation),
            has_mat => self.state.setup.panel.edge != Edge::default(),
            own => VERSION,
            board => self.board(),
        }
    }

    /// The picture of a plugin, that of its sample while it waits for a calendar or a place, or only
    /// its name if it cannot draw one now.
    fn print(&self, id: &str) -> Value {
        let screen = self.state.setup.screen(id);
        let sample = screen.and_then(|(its, _)| self.waiting(its));
        let own = || {
            self.state
                .draws(id)
                .then(|| format!("/tiles/{}", escape_all(id)))
        };
        context! {
            src => sample.map_or_else(own, |(sample, _)| sample),
            name => self.title(id),
        }
    }

    fn all_problems(&self) -> Value {
        let (plugins, panel) = self.problems();
        let screens = self.settings().screens.iter();
        let prints: BTreeMap<_, _> = screens.map(|its| (&*its.id, self.print(&its.id))).collect();
        context! { count => plugins.len() + panel.len(), plugins, panel, prints }
    }

    /// Everyone who is signed in, the one that asks first.
    fn devices(&self) -> Value {
        let is_own = |phone: &Phone| self.phone.as_ref().is_some_and(|own| own.id == phone.id);
        let mut phones: Vec<_> = self.phones.iter().collect();
        phones.sort_by_key(|phone| Reverse(is_own(phone)));
        let phones = phones.into_iter().map(|phone| {
            let is_own = is_own(phone);
            let (day, key) = match is_own {
                true => (phone.since, "since"),
                false => (phone.seen, "seen"),
            };
            let day = day.map(|day| self.day_in_words(day, key));
            context! { id => phone.id, name => self.device(&phone.name), is_own, day }
        });
        let (address, name) = &self.state.door;
        let port = address
            .as_ref()
            .and_then(|address| address.rsplit_once(':'));
        context! {
            phones => phones.collect::<Vec<_>>(),
            address,
            name => port.map(|(_, port)| format!("{name}.local:{port}")),
            buttons => &self.state.setup.panel.buttons,
        }
    }

    /// "Android phone 2" for `Android 2`.
    fn device(&self, name: &str) -> String {
        let (kind, number) = match name.split_once(' ') {
            Some((kind, number)) => (kind, format!(" {number}")),
            None => (name, String::new()),
        };
        let key = match kind {
            "Android" => "android",
            "Windows" | "Mac" | "Linux" => "computer",
            "Browser" => "browser",
            _ => return name.to_owned(),
        };
        let kind = self.text_with(
            &format!("settings.phones.kinds.{key}"),
            json!({ "name": kind }),
        );
        kind + &number
    }

    /// "Last here yesterday", "Last here on 14 December".
    fn day_in_words(&self, day: Date, key: &str) -> String {
        let today = self.today();
        let which = match day {
            _ if Some(day) == today => "today",
            _ if today.and_then(|today| today.yesterday().ok()) == Some(day) => "yesterday",
            _ => "on",
        };
        let vars = json!({ "date": self.formats().long_date(day) });
        self.text_with(&format!("settings.phones.{key}.{which}"), vars)
    }

    /// A row for each button after the first, with everything that it can do.
    fn button_rows(&self) -> Value {
        let setup = &self.state.setup;
        let names = &setup.panel.buttons;
        let rows = names.iter().enumerate().skip(1);
        let rows = rows.map(|(place, name)| self.button_row(place, name));
        let change = Change::Buttons {
            roles: BTreeMap::new(),
            labels: false,
        };
        context! {
            names,
            rows => rows.collect::<Vec<_>>(),
            // With one button this is what holding it does.
            offers => self.offers(1),
            labels => setup.settings.labels,
            has_light => setup.panel.light && setup.settings.light,
            hidden => self.hidden(&change),
        }
    }

    /// The button at this place in the row, from 0. What it does without a role of its own has the
    /// value `offer`, so a page that is sent as it was changes nothing.
    fn button_row(&self, place: usize, name: &str) -> Value {
        let setup = &self.state.setup;
        let chosen = setup.settings.buttons.get(name);
        let means = |role: Option<&Role>| {
            let mut settings = setup.settings.clone();
            settings.buttons.remove(name);
            let role = role.map(|role| (name.to_owned(), role.clone()));
            settings.buttons.extend(role);
            meaning(Press::Short(place), &settings, &setup.panel)
        };
        let (standard, now) = (means(None), means(chosen));
        let refused = self.refused.as_ref();
        let typed = refused.and_then(|(form, _)| form.get(&format!("buttons.{name}")));
        let option = |its: Role, words: String, word: String, note: String| {
            let does = means(Some(&its));
            let is_own = match typed {
                Some(typed) => typed == role(Some(&its)),
                // Who chooses "nothing" means it, also when there is a Calendar one day.
                None => chosen == Some(&its) || (chosen.is_some() && does == Meaning::Nothing),
            };
            let value = match is_own || does != standard {
                true => role(Some(&its)),
                false => role(None),
            };
            context! { value, words, word, note, is_on => does == now }
        };
        let offer = |number: usize, words| {
            option(
                Role::Action(number),
                words,
                self.action(number),
                self.offers(number),
            )
        };
        let mut plugin = vec![offer(place, self.text("roles.offer"))];
        // Nobody counts from 0, but a file can say so.
        if let Some(Role::Action(number)) = chosen
            && ![0, place].contains(number)
        {
            let words = self.text_with("roles.action", json!({ "number": number }));
            plugin.push(offer(*number, words));
        }
        let screens = setup.settings.screens.iter().map(|screen| {
            let title = self.title(&screen.id);
            let note = self.text("settings.buttons.again");
            option(Role::Screen(screen.id.clone()), title.clone(), title, note)
        });
        let refresh = own_text("buttons.refresh", &self.lang);
        let others = [
            (Role::Refresh, "settings.buttons.refresh", refresh),
            (Role::Nothing, "settings.buttons.nothing", String::new()),
        ];
        let others =
            others.map(|(role, key, word)| option(role, self.text(key), word, String::new()));
        context! {
            name,
            plugin,
            screens => screens.collect::<Vec<_>>(),
            others => others.to_vec(),
        }
    }

    /// The name of this action of the plugin on the panel, as it is there now.
    fn action(&self, number: usize) -> String {
        let action = self.status.actions.get(number - 1);
        action.map(|(_, label)| label.clone()).unwrap_or_default()
    }

    /// What the plugins of the list have for this number: "“Weather”: “Hours”".
    fn offers(&self, number: usize) -> String {
        let mut known = Vec::new();
        let mut offers = Vec::new();
        for screen in &self.settings().screens {
            let Some(plugin) = self.state.plugins.get(&screen.plugin) else {
                continue;
            };
            let action = plugin.manifest.actions.get(number - 1);
            let Some(action) = action.filter(|_| !known.contains(&&screen.plugin)) else {
                continue;
            };
            known.push(&screen.plugin);
            let first = plugin.manifest.views.first().map(String::as_str);
            let label = action_label(plugin, action, first, &self.lang);
            let name = title(plugin, &plugin.manifest.name, &self.lang);
            let offer = json!({ "plugin": self.quoted(&name), "action": self.quoted(&label) });
            offers.push(self.text_with("settings.buttons.of_plugin", offer));
        }
        match offers.is_empty() {
            true => self.text("settings.buttons.unused"),
            false => self.sentence(&self.list(offers)),
        }
    }

    fn places(&self) -> Value {
        let settings = self.settings();
        let own = settings.screens.iter().filter(|its| its.place.is_some());
        let own = own.map(|its: &Screen| self.quoted(&self.title(&its.id)));
        // It has only to be of the right kind.
        let place = Place {
            name: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            time_zone: String::new(),
        };
        context! {
            place => settings.place.as_ref().map(|place| &place.name),
            own => self.list(own),
            hidden => self.hidden(&Change::Place { place, region: None }),
        }
    }

    fn tongues(&self) -> Value {
        let settings = self.settings();
        let change = Change::Language {
            lang: String::new(),
            imperial: Some(false),
            twelve_hours: Some(false),
        };
        let evening = time(18, 30, 0, 0);
        let clocks = [("24", false), ("12", true)];
        let clocks =
            clocks.map(|(hours, twelve)| (hours, formats(&self.lang, twelve).clock(evening)));
        context! {
            languages => languages(),
            language => settings.language(),
            imperial => settings.imperial,
            twelve_hours => settings.twelve_hours,
            clocks => clocks.to_vec(),
            hidden => self.hidden(&change),
        }
    }

    /// The ways to hang the frame, for the macro `hanging`.
    pub(super) fn turns(&self) -> Vec<Value> {
        let turns = [Turn::None, Turn::Half, Turn::Right, Turn::Left];
        let turns = turns.map(|turn| {
            context! {
                degrees => degrees(turn),
                is_tall => is_tall(turn),
                is_on => turn == self.settings().rotation,
            }
        });
        turns.to_vec()
    }

    fn frame(&self) -> Value {
        let setup = &self.state.setup;
        let (settings, panel) = (&setup.settings, &setup.panel);
        let (wide, high) = panel.whole();
        // It is turned already.
        let (width, height) = settings.rotation.size(wide, high);
        let millimetres = |dots: u32| (dots * panel.dot_um + 500) / 1000;
        let margins = (panel.most_margin > 0).then_some(settings.margins);
        let sides = margins.map(|its| {
            let sides = form::SIDES.iter().zip(form::margins(&its));
            let sides = sides.map(|(name, margin)| {
                // More counts no more, and could not be saved.
                context! { name => *name, margin => margin.min(panel.most_margin) }
            });
            sides.collect::<Vec<_>>()
        });
        let change = Change::Panel {
            rotation: settings.rotation,
            fast: panel.fast.map(|_| settings.fast),
            light: panel.light.then_some(settings.light),
            margins,
        };
        context! {
            name => &self.state.panel_name,
            width,
            height,
            turns => self.turns(),
            sides,
            wide_mm => millimetres(wide),
            high_mm => millimetres(high),
            buttons => &panel.buttons,
            has_plugin => setup.list().next().is_some(),
            fast_seconds => panel.fast.map(|time| time.as_secs_f64().round() as u64),
            fast => settings.fast,
            has_light => panel.light,
            light => settings.light,
            hidden => self.hidden(&change),
        }
    }

    /// `project`: its address. Without one nothing is said about newer versions.
    pub fn about(&self, project: Option<&str>) -> String {
        let own: Option<Version> = VERSION.parse().ok();
        let newest = self.newest.filter(|_| project.is_some());
        let newer = newest.filter(|newest| own.is_some_and(|own| *newest > own));
        let newer = newer.map(|its| format!("{}.{}.{}", its.major, its.minor, its.patch));
        let ending = self.progress().and_then(ending);
        let values = context! {
            own => VERSION,
            project,
            is_latest => newest.is_some() && newer.is_none(),
            newer,
            ending,
            can_update => self.state.system.is_some(),
            parts => PARTS.to_vec(),
        };
        self.render("about.html", values)
    }
}

/// What does at a computer what the board has not done.
fn command(progress: Progress) -> Option<&'static str> {
    match progress {
        Progress::Failed(Wish::Off) => Some("sudo poweroff"),
        Progress::Failed(Wish::Restart) => Some("sudo reboot"),
        _ => None,
    }
}

/// The end of the key that says what has become of an update.
fn ending(progress: Progress) -> Option<&'static str> {
    match progress {
        Progress::NoNetwork => Some("network"),
        Progress::NeedsComputer => Some("terminal"),
        Progress::WentBack => Some("back"),
        Progress::Failed(Wish::Update) => Some("failed"),
        _ => None,
    }
}

/// Whether the phones and computers in the list are drawn with a keyboard.
fn is_computer(phone: &Phone) -> bool {
    !["iPhone", "iPad", "Android"]
        .iter()
        .any(|kind| phone.name.starts_with(kind))
}

fn is_tall(turn: Turn) -> bool {
    turn.size(1, 2) == (2, 1)
}
