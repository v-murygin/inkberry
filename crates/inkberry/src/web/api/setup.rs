//! What can be set, and how it is set now.

use std::sync::Arc;

use axum::extract::State as Of;
use axum::http::Uri;
use axum::http::header::HeaderMap;
use axum::response::Response;
use inkberry_core::change::offered;
use inkberry_core::data::Shared;
use inkberry_core::manifest::{Help, Manifest, Needs, Setting, SettingKind};
use inkberry_core::settings::{Hours, Screen, look as look_of};
use serde_json::{Value, json};

use super::{LANG, answer, look};
use crate::plugins::{Plugin, title};
use crate::themes;
use crate::web::live::lock;
use crate::web::pages::form::role;
use crate::web::pages::{Visit, days, languages};
use crate::web::site::Site;

/// Made key by key: `Settings` and what is in it would write keys and the links of calendars.
pub(super) async fn setup(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    // The texts are English, but what is set stays as it is.
    let lang = lock(&site.state).setup.settings.language().to_owned();
    let visit = look(&site, &headers, &uri);
    let settings = &visit.state.setup.settings;
    let screens = settings.screens.iter();
    answer(json!({
        "schedule": {
            "order": screens.clone().map(|its| &its.id).collect::<Vec<_>>(),
            "change_every_minutes": settings.change_every_minutes,
            "by_hand_minutes": settings.by_hand_minutes,
        },
        "panel": panel(&visit, &lang),
        "plugins": screens.map(|its| plugin(&visit, its)).collect::<Vec<_>>(),
    }))
}

/// What the panel cannot do is left out, as on the pages.
fn panel(visit: &Visit, lang: &str) -> Value {
    let (settings, panel) = (&visit.state.setup.settings, &visit.state.setup.panel);
    let langs = languages().into_iter();
    let mut its = json!({
        "language": lang,
        "languages": langs.map(|(lang, name)| choice(lang, name)).collect::<Vec<_>>(),
        "units": units(settings.imperial),
        "clock": if settings.twelve_hours { "12" } else { "24" },
        "place": settings.place,
        "rotation": settings.rotation,
    });
    if panel.fast.is_some() {
        its["fast"] = settings.fast.into();
    }
    if panel.light {
        its["light"] = settings.light.into();
    }
    if panel.most_margin > 0 {
        its["margins"] = json!(settings.margins);
    }
    if !panel.buttons.is_empty() {
        // The first one belongs to the system.
        let buttons = panel.buttons.iter().skip(1);
        let roles = buttons.map(|name| (name.clone(), role(settings.buttons.get(name)).into()));
        its["buttons"] = Value::Object(roles.collect());
        its["labels"] = settings.labels.into();
    }
    its
}

fn units(imperial: bool) -> &'static str {
    match imperial {
        true => "imperial",
        false => "metric",
    }
}

fn choice(id: &str, label: String) -> Value {
    json!({ "id": id, "label": label })
}

/// One in the list. What its page does not offer is left out.
fn plugin(visit: &Visit, screen: &Screen) -> Value {
    let today = visit.today();
    let mut its = json!({
        "id": screen.id,
        "plugin": screen.plugin,
        "title": visit.title(&screen.id),
        "name": screen.name,
        "hours": screen.when.as_ref().map(hours),
        "out": screen.out,
        "rest": today.is_some() && screen.rests_on == today,
        "settings": [],
    });
    let Some(plugin) = visit.state.plugins.get(&screen.plugin) else {
        return its; // its folder is gone
    };
    let manifest = &plugin.manifest;
    let looks = plugin.looks();
    if looks.len() > 1 {
        its["look"] = look_of(screen, manifest, &themes::names()).into();
        let looks = looks.into_iter();
        its["looks"] = looks.map(|its| choice(its, visit.theme(its))).collect();
    }
    if let [first, _, ..] = &manifest.views[..] {
        let chosen = screen.view.as_ref();
        let chosen = chosen.filter(|view| manifest.views.contains(view));
        its["view"] = json!(chosen.unwrap_or(first));
        let views = manifest.views.iter();
        its["views"] = views
            .map(|its| choice(its, visit.view(plugin, its)))
            .collect();
    }
    let uses = |shared| manifest.uses.contains(&shared);
    if uses(Shared::Weather) || uses(Shared::Place) {
        its["place"] = json!(screen.place);
    }
    if uses(Shared::Weather) {
        its["units"] = json!(screen.imperial.map(units));
    }
    if let Some(stranger) = visit.state.stranger(&screen.id) {
        its["certificate"] = json!({
            "site": stranger.site.name(),
            "fingerprint": stranger.fingerprint,
        });
    }
    let settings = offered(manifest, &visit.state.setup.panel);
    let settings = settings.map(|its| setting(visit, plugin, manifest, screen, its));
    its["settings"] = settings.collect();
    its
}

/// All seven days are kept as none.
fn hours(hours: &Hours) -> Value {
    let time = |time: jiff::civil::Time| time.strftime("%H:%M").to_string();
    json!({
        "from": time(hours.from),
        "to": time(hours.to),
        "days": days(hours).collect::<Vec<_>>(),
    })
}

/// Of a secret only whether it is there.
fn setting(
    visit: &Visit,
    plugin: &Plugin,
    manifest: &Manifest,
    screen: &Screen,
    setting: &Setting,
) -> Value {
    let Setting { key, kind, .. } = setting;
    let mut its = json!({
        "key": key,
        "type": word(*kind),
        "label": visit.label(plugin, setting),
    });
    match kind {
        SettingKind::Secret => its["is_set"] = screen.secrets.contains_key(key).into(),
        _ => its["value"] = manifest.settings_with(&screen.settings)[key].clone(),
    }
    match kind {
        SettingKind::Choice => {
            let label = |option: &String| {
                let keys = [format!("t:{key}.{option}")];
                visit.word(plugin, &keys, option).0
            };
            let options = setting.options.iter();
            its["options"] = options.map(|its| choice(its, label(its))).collect();
        }
        SettingKind::Calendar => {
            let calendars = visit.state.setup.settings.calendars.iter();
            its["options"] = calendars
                .map(|its| choice(&its.name, its.name.clone()))
                .collect();
        }
        SettingKind::Secret | SettingKind::Address => its["optional"] = setting.optional.into(),
        SettingKind::Bool | SettingKind::Text | SettingKind::Date => {}
    }
    if let Some(Needs::Setting { key, values }) = &setting.needs {
        its["needs"] = json!({ "key": key, "values": values });
    }
    if let Some(Help { cost, link, steps }) = &setting.help {
        let say = |text: &String| title(plugin, text, LANG);
        its["help"] = json!({
            "cost": cost.as_ref().map(say),
            "link": link,
            "steps": steps.iter().map(say).collect::<Vec<_>>(),
        });
    }
    its
}

/// As `plugin.toml` has it.
fn word(kind: SettingKind) -> &'static str {
    match kind {
        SettingKind::Bool => "bool",
        SettingKind::Text => "text",
        SettingKind::Date => "date",
        SettingKind::Choice => "choice",
        SettingKind::Calendar => "calendar",
        SettingKind::Secret => "secret",
        SettingKind::Address => "address",
    }
}
