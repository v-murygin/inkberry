//! `inkberry check`: draws every picture of a plugin and lists what is wrong.

use std::path::Path;

use inkberry_core::image::Palette;
use inkberry_core::job::Part;
use inkberry_core::manifest::{Action, Manifest, Ready};
use serde::Serialize;

use crate::job::run_job;
use crate::languages::{self, LOCALES};
use crate::plugins::{
    LONGEST_ABOUT, LONGEST_NAME, Plugin, SIZES, find_text, own, read_sample, sample_request,
    sample_requests, view_name, written,
};
use crate::themes;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub plugin: String,
    pub ok: bool,
    /// How many were tried.
    pub pictures: usize,
    pub problems: Vec<Problem>,
    /// What it lacks on the phone. They do not count for `ok`.
    pub hints: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The first picture that has it.
    pub picture: Option<String>,
    pub text: String,
}

impl Verdict {
    pub fn new(
        plugin: &str,
        pictures: usize,
        problems: Vec<Problem>,
        hints: Vec<String>,
    ) -> Verdict {
        Verdict {
            plugin: plugin.to_owned(),
            ok: problems.is_empty(),
            pictures,
            problems,
            hints,
        }
    }
}

/// Has `program` draw every picture, even if some fail.
pub fn check(program: &Path, plugin: &Plugin) -> Verdict {
    let mut problems = Vec::new();
    for text in missing_texts(plugin) {
        add(&mut problems, None, text);
    }
    for text in wrong_looks(plugin) {
        add(&mut problems, None, text);
    }
    let mut requests = sample_requests(plugin, &plugin.looks()).unwrap_or_else(|error| {
        add(&mut problems, None, error);
        Vec::new()
    });
    for (name, request) in &mut requests {
        leave_out_others(&mut request.plugin.texts, &request.locale.lang);
        let found = match run_job(program, request) {
            Ok((reply, _)) => reply.problems,
            Err(error) => vec![error.to_string()],
        };
        for text in found {
            add(&mut problems, Some(name), text);
        }
    }
    for text in summary_problems(program, plugin) {
        add(&mut problems, None, text);
    }
    let id = &plugin.manifest.id;
    Verdict::new(id, requests.len(), problems, hints(plugin))
}

/// Keeps the texts in a language and in English: a third one would hide that a text is missing.
fn leave_out_others(texts: &mut Vec<(String, String)>, lang: &str) {
    texts.retain(|(name, _)| name == lang || name == "en");
}

/// Themes that this program does not have, and layouts that nobody can choose.
fn wrong_looks(plugin: &Plugin) -> Vec<String> {
    let named = plugin.manifest.looks.iter().flatten();
    let unknown = named.filter_map(|look| themes::check(look).err());
    let unknown = unknown.map(|error| format!("looks: {error}"));
    let looks = plugin.looks();
    let layouts = plugin.layouts.iter().filter_map(|(theme, _)| {
        let error = match themes::check(theme) {
            Ok(()) if looks.contains(&theme.as_str()) => return None,
            Ok(()) => format!("`looks` does not name `{theme}`"),
            Err(error) => error,
        };
        Some(format!("themes/{theme}.html: {error}"))
    });
    unknown.chain(layouts).collect()
}

/// What makes the plugin poorer on the phone, but not wrong.
fn hints(plugin: &Plugin) -> Vec<String> {
    let Manifest {
        name,
        about,
        another,
        looks,
        credit,
        sources,
        ..
    } = &plugin.manifest;
    let lacks = [
        (about.is_none(), "no `about`: nobody reads what it shows"),
        (
            looks.is_none(),
            "no `looks`: it is always drawn in `calendar`; an empty list says that it is meant so",
        ),
        (
            credit.is_none() && !sources.is_empty(),
            "no `credit`: nobody reads whom its data are from",
        ),
    ];
    let lacks = lacks.into_iter().filter(|(is_lacking, _)| *is_lacking);
    let credit = credit.as_ref().map(|credit| &credit.name);
    let texts = [
        ("name", Some(name), LONGEST_NAME),
        ("another", another.as_ref(), LONGEST_NAME),
        ("credit", credit, LONGEST_NAME),
        ("about", about.as_ref(), LONGEST_ABOUT),
    ];
    let long = texts.into_iter().filter_map(|(field, text, most)| {
        let langs = plugin.texts.iter().map(|(lang, _)| lang.as_str());
        let texts = langs
            .chain(["en"])
            .filter_map(|lang| written(&plugin.texts, text?, lang));
        let longest = texts.map(|text| text.chars().count()).max()?;
        let hint = format!("`{field}` has {longest} letters, the pages show {most}");
        (longest > most).then_some(hint)
    });
    let lacks = lacks.map(|(_, hint)| hint.to_owned());
    lacks.chain(long).collect()
}

/// Draws Home with the plugin's screen, once for each sample and language, and gives what is wrong
/// with `summary.txt`.
fn summary_problems(program: &Path, plugin: &Plugin) -> Vec<String> {
    let Some(summary) = &plugin.summary else {
        return Vec::new();
    };
    let home = &own()[0];
    let (name, day) = &home.samples[0];
    let day = read_sample(name, day).expect("the sample of Home is tested");
    let samples = plugin.samples.iter();
    // One that cannot be read has been named already.
    let samples = samples.filter_map(|(name, json)| read_sample(name, json).ok());
    let mut problems = Vec::new();
    for sample in samples {
        for (lang, _) in LOCALES {
            let mut request = sample_request(home, &day, "colour", lang, SIZES[0], Palette::Mono);
            let mut texts = languages::layers(&plugin.texts, lang);
            leave_out_others(&mut texts, lang);
            (request.now, request.locale.time_zone) = (sample.now, sample.time_zone.clone());
            request.parts = vec![Part {
                title: plugin.name("en"),
                button: None,
                presses: 0,
                summary: Some(summary.clone()),
                texts,
                settings: plugin.manifest.settings_with(&sample.settings),
                state: sample.state.clone(),
                data: sample.data.clone(),
                time_zone: None,
            }];
            problems.extend(match run_job(program, &request) {
                Ok((reply, _)) => reply.problems,
                Err(error) => vec![error.to_string()],
            });
        }
    }
    problems
}

/// Looks for the texts that the manifest names. English is enough: every language falls back to it.
fn missing_texts(plugin: &Plugin) -> Vec<String> {
    let plugin = &mut plugin.clone();
    leave_out_others(&mut plugin.texts, "en");
    let Manifest {
        name,
        about,
        another,
        actions,
        views,
        settings,
        ..
    } = &plugin.manifest;
    let mut missing = Vec::new();
    let mut look = |text: &str, view: Option<&String>| {
        let Some(key) = text.strip_prefix("t:") else {
            return;
        };
        let found = match view {
            Some(view) => view_name(plugin, key, view, "en"),
            None => find_text(&plugin.texts, key, "en"),
        };
        missing.extend(found.err());
    };
    let texts = [Some(name), about.as_ref(), another.as_ref()];
    texts.iter().flatten().for_each(|text| look(text, None));
    for Action { label, does, .. } in actions {
        match does {
            Some(Ready::SwitchView) => views.iter().for_each(|view| look(label, Some(view))),
            _ => look(label, None),
        }
    }
    for setting in settings {
        setting.label.iter().for_each(|label| look(label, None));
        for option in &setting.options {
            look(&format!("t:{}.{option}", setting.key), None);
        }
    }
    missing
}

/// Leaves out what another picture has as well.
fn add(problems: &mut Vec<Problem>, picture: Option<&String>, text: String) {
    if problems.iter().all(|problem| problem.text != text) {
        let picture = picture.cloned();
        problems.push(Problem { picture, text });
    }
}
