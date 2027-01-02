//! The photos of a plugin: the wall on its page, and a page for each.

use std::hash::{DefaultHasher, Hash, Hasher};

use inkberry_core::data::{Fit, Shared};
use inkberry_core::manifest::{Manifest, Ready, Setting};
use inkberry_core::settings::Screen;
use jiff::civil::Date;
use minijinja::{Value, context};
use serde_json::json;

use super::{Visit, whole_texts};
use crate::fetch::escape_all;
use crate::photos::{MOST_PHOTOS, Photos, added};

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("photos.html", include_str!("../../../pages/photos.html")),
    ("photo.html", include_str!("../../../pages/photo.html")),
];

/// The page at `visit.path`, if it is that of a photo.
pub(super) fn page(visit: &Visit) -> Option<String> {
    let parts: Vec<_> = visit.path.split('/').collect();
    match parts[..] {
        ["plugins", id, "photos", name] => visit.photo(id, name),
        _ => None,
    }
}

impl Visit {
    /// The names of a screen's photos, the newest first.
    fn photos(&self, id: &str) -> Vec<&str> {
        let names = self.state.photos.get(id).into_iter().flatten();
        names.rev().map(|name| &**name).collect()
    }

    /// The part with all photos, for `photos.html`. None: the plugin shows no photos.
    pub(super) fn wall(&self, screen: &Screen, manifest: &Manifest) -> Option<Value> {
        if !manifest.uses.contains(&Shared::Photos) {
            return None;
        }
        let names = self.photos(&screen.id);
        let rows = names.iter().zip(1..).map(|(name, number)| {
            let date = self.added_on(name);
            let key = date.as_ref().map_or("photos.alt", |_| "photos.alt_on");
            context! {
                address => photo_page(&screen.id, name),
                src => self.photo_address(screen, name),
                alt => self.text_with(key, json!({ "number": number, "date": date })),
            }
        });
        let due = self.state.due.get(&screen.id);
        Some(context! {
            css => "photos",
            js => "photos",
            rows => rows.collect::<Vec<_>>(),
            due => due.map(|name| photo_page(&screen.id, name)),
            is_full => names.len() >= MOST_PHOTOS,
            most => MOST_PHOTOS,
        })
    }

    /// All photos of a plugin, for a program. None: the plugin shows none.
    pub(in crate::web) fn photos_told(&self, id: &str) -> Option<serde_json::Value> {
        let (_, manifest) = self.state.setup.screen(id)?;
        if !manifest.uses.contains(&Shared::Photos) {
            return None;
        }
        let files = Photos::new(&self.state.data, id).ok();
        let photos = self.photos(id).into_iter().map(|name| {
            let size = files.as_ref().and_then(|files| files.size(name).ok());
            let mut its = json!({
                "name": name,
                "added": added(name),
                "width": size.map(|(width, _)| width),
                "height": size.map(|(_, height)| height),
            });
            let (fit, hand) = self.fit(id, name);
            its["fit"] = fit.into();
            if let Some((x, y, wanted)) = hand {
                let fit = Fit::Hand { x, y, size: wanted };
                let drawn = size.map_or(wanted, |size| self.drawn_size(fit, size));
                (its["x"], its["y"], its["size"]) = (x.into(), y.into(), drawn.into());
            }
            its
        });
        Some(json!({
            "id": id,
            "photos": photos.collect::<Vec<_>>(),
            "most": MOST_PHOTOS,
            "due": self.state.due.get(id),
        }))
    }

    /// The size with which the panel shows a photo of this width and height.
    fn drawn_size(&self, fit: Fit, photo: (u32, u32)) -> f64 {
        let panel = &self.state.setup.panel;
        fit.size(photo, (panel.width, panel.height))
    }

    /// The same for a program that places one. None if the photo cannot be read.
    pub(in crate::web) fn size_told(&self, id: &str, name: &str, fit: Fit) -> Option<f64> {
        let files = Photos::new(&self.state.data, id).ok()?;
        Some(self.drawn_size(fit, files.size(name).ok()?))
    }

    /// The choice for a photo, as `fitted` has it, with the place and size of `hand`.
    pub(in crate::web) fn fit(
        &self,
        id: &str,
        name: &str,
    ) -> (&'static str, Option<(f64, f64, f64)>) {
        let state = self.state.states.get(id);
        match state.and_then(|its| Fit::chosen(its, name)) {
            None => ("auto", None),
            Some(Fit::Whole) => ("whole", None),
            Some(Fit::Fill) => ("fill", None),
            Some(Fit::Hand { x, y, size }) => ("hand", Some((x, y, size))),
        }
    }

    /// Adds what photos.js needs on the page of a plugin with photos.
    pub(super) fn add_photo_data(&self, id: Option<&str>, data: &mut serde_json::Value) {
        let panel = &self.state.setup.panel;
        let mut texts = whole_texts(&["photos"], &self.lang);
        let mut texts = texts["photos"].take();
        data["photos"] = json!({
            "screen": id,
            "width": panel.width,
            "height": panel.height,
            "texts": texts["script"].take(),
            "wrong": texts["wrong"].take(),
        });
    }

    /// "6 photos."
    pub(super) fn photo_count(&self, id: &str) -> Option<String> {
        self.about_photos(id, "photos.count")
    }

    /// What is erased with the plugin.
    pub(super) fn lost_photos(&self, id: &str) -> Option<String> {
        self.about_photos(id, "photos.lost")
    }

    fn about_photos(&self, id: &str, key: &str) -> Option<String> {
        let count = self.photos(id).len();
        (count > 0).then(|| self.text_with(key, json!({ "count": count })))
    }

    /// Below the setting that says how often the photos change: the button that does it, too.
    pub(super) fn next_photo(&self, manifest: &Manifest, setting: &Setting) -> Option<String> {
        let every = manifest.photos.as_ref()?.every.as_ref()?;
        let button = self.button(manifest, |its| its.does == Some(Ready::NextPage));
        let button = button.filter(|_| *every == setting.key)?;
        Some(self.text_with("photos.next", json!({ "button": button })))
    }

    fn photo(&self, id: &str, name: &str) -> Option<String> {
        let (screen, _) = self.state.setup.screen(id)?;
        let names = self.photos(id);
        let (place, count) = (names.iter().position(|its| *its == name)?, names.len());
        let beside = |steps: usize| photo_page(id, names[(place + steps) % count]);

        let state = &self.state;
        let panel = (state.setup.panel.width, state.setup.panel.height);
        let size = Photos::new(&state.data, id).ok();
        let size = size.and_then(|photos| photos.size(name).ok());
        let size = size.unwrap_or(panel);
        let (fit, hand) = self.fit(id, name);
        let hand = hand.map(|(x, y, size)| context! { x, y, size });
        let vars = json!({ "number": place + 1, "count": count });
        let date = self.added_on(name);
        Some(self.render(
            "photo.html",
            context! {
                title => self.text_with("photos.one.title", vars),
                lead => date.map(|date| self.text_with("photos.one.added", json!({ "date": date }))),
                back => format!("/plugins/{}", escape_all(id)),
                plugin => self.title(id),
                action => format!("/photos/{}/{}", escape_all(id), escape_all(name)),
                src => self.photo_address(screen, name),
                previous => (count > 1).then(|| beside(count - 1)),
                next => (count > 1).then(|| beside(1)),
                photo => context! { width => size.0, height => size.1 },
                panel => context! { width => panel.0, height => panel.1 },
                fit,
                hand,
                says => self.says(size, panel),
            },
        ))
    }

    /// What each choice does with a photo, one sentence for each.
    fn says(&self, photo: (u32, u32), panel: (u32, u32)) -> Value {
        let lost = json!({ "lost": Fit::loss(photo, panel) });
        let is_narrow =
            u64::from(photo.0) * u64::from(panel.1) < u64::from(photo.1) * u64::from(panel.0);
        let (whole, fill) = match is_narrow {
            true => ("white_sides", "cut_ends"),
            false => ("white_ends", "cut_sides"),
        };
        let say = |key: &str| self.text_with(&format!("photos.one.{key}"), lost.clone());
        if Fit::is_idle(photo, panel) {
            let same = say("same");
            return context! { auto => &same, whole => &same, fill => &same };
        }
        let auto = match Fit::usual(photo, panel) {
            Fit::Fill => fill,
            _ => "all",
        };
        context! { auto => say(auto), whole => say(whole), fill => say(fill) }
    }

    /// The address of a photo as the panel shows it. `v` is another one for another picture, so that
    /// a browser can keep it.
    fn photo_address(&self, screen: &Screen, name: &str) -> String {
        let setup = &self.state.setup;
        let looks = Screen {
            name: None,
            when: None,
            out: false,
            rests_on: None,
            ..screen.clone()
        };
        let state = self.state.states.get(&screen.id);
        let chosen = state.and_then(|state| Fit::chosen(state, name));
        let mut hasher = DefaultHasher::new();
        let panel = (
            setup.panel.width,
            setup.panel.height,
            setup.settings.rotation,
        );
        json!([panel, looks, chosen]).to_string().hash(&mut hasher);
        let address = format!("/photos/{}/{}", escape_all(&screen.id), escape_all(name));
        format!("{address}?v={:x}", hasher.finish())
    }

    /// The day when a photo was added: "24 December", with the year if it is another one.
    fn added_on(&self, name: &str) -> Option<String> {
        let day = self.state.setup.zone().to_datetime(added(name)?).date();
        let formats = self.formats();
        let is_old = self.today().map(Date::year) != Some(day.year());
        Some(match is_old {
            true => formats.date_with_year(day),
            false => formats.long_date(day),
        })
    }
}

pub(in crate::web) fn photo_page(id: &str, name: &str) -> String {
    format!("/plugins/{}/photos/{}", escape_all(id), escape_all(name))
}
