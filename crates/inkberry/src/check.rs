//! `inkberry check`: draws every picture of a plugin and lists what is wrong.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use inkberry_core::data::Sample;
use inkberry_core::i18n::missing_forms;
use inkberry_core::image::Palette;
use inkberry_core::job::Part;
use inkberry_core::load::{LoadRequest, Secrets};
use inkberry_core::manifest::{Action, Category, Help, LATER, Manifest, Ready, came_later};
use inkberry_core::rights::Rights;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;

use crate::fetch::Site;
use crate::job::{self, run_job, summary};
use crate::languages::{self, LOCALES, base};
use crate::plugins::{
    LONGEST_ABOUT, LONGEST_NAME, Plugin, SIZES, draw_sample, find_text, is_built_in, langs_of, own,
    read_sample, sample_data, sample_request, sample_requests, sample_state, view_name, written,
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
    /// What `summary.txt` makes of each sample.
    pub home: Vec<Lines>,
    /// Only with `--publish`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lacks: Option<Vec<Lack>>,
}

/// What a plugin lacks before others can have it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lack {
    pub text: String,
    pub weight: Weight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    /// Nobody can install it from a link.
    ForALink,
    ForTheList,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The first picture that has it, or the sample and the language of Home.
    pub picture: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lines {
    pub sample: String,
    pub lang: String,
    /// None: Home shows only the name.
    pub lines: Vec<String>,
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
            home: Vec::new(),
            lacks: None,
        }
    }

    /// Also names what others need. The folder is that of the plugin.
    pub fn with_lacks(mut self, plugin: &Plugin, folder: &Path) -> Verdict {
        let lacks = for_others(plugin, folder);
        self.ok &= lacks.iter().all(|lack| lack.weight != Weight::ForALink);
        self.lacks = Some(lacks);
        self
    }
}

/// Whoever takes one of these ids stands in the way of others.
const EXAMPLES: [&str; 2] = ["rates", "plants"];

pub fn for_others(plugin: &Plugin, folder: &Path) -> Vec<Lack> {
    let Manifest {
        id,
        name,
        version,
        author,
        licence,
        category,
        about,
        credit,
        ..
    } = &*plugin.manifest;
    let mut lacks = Vec::new();
    let mut lack = |is_lacking: bool, weight: Weight, text: &str| {
        if is_lacking {
            let text = text.to_owned();
            lacks.push(Lack { text, weight });
        }
    };
    lack(
        is_built_in(id),
        Weight::ForALink,
        &format!("`{id}` is the name of a built-in plugin"),
    );
    lack(
        version.is_none(),
        Weight::ForALink,
        "no `version`: write \"1.0.0\", and a higher one with every change that others shall get",
    );
    lack(
        author.is_none(),
        Weight::ForALink,
        "no `author`: people want to know who made it",
    );
    let english = plugin.texts.iter().filter(|(lang, _)| lang == "en");
    let english: Vec<_> = english.cloned().collect();
    let is_english = |text: &String| written(&english, text, "en").is_some();
    lack(
        !is_english(name),
        Weight::ForALink,
        "no English `name`: whoever has another language reads the English one",
    );
    lack(
        !about.as_ref().is_some_and(is_english),
        Weight::ForALink,
        "no English `about`: one sentence that says what it shows",
    );
    lack(
        plugin.samples.is_empty(),
        Weight::ForALink,
        "no sample: nobody sees how it looks before installing it",
    );
    // A built-in one has no folder, and no manifest either.
    let manifest = fs::read_to_string(folder.join("plugin.toml")).unwrap_or_default();
    for (name, since) in came_later(&manifest, |file| folder.join(file).exists(), LATER) {
        lack(
            true,
            Weight::ForALink,
            &format!("`{name}` needs `inkberry = \"{since}\"` or higher"),
        );
    }
    let words = Category::ALL.map(Category::word).join(", ");
    lack(
        category.is_none(),
        Weight::ForTheList,
        &format!("no `category`: one of {words}"),
    );
    lack(
        licence.is_none(),
        Weight::ForTheList,
        "no `licence`: what others may do with it, such as \"MIT\", with its text in a file LICENSE",
    );
    lack(
        licence.is_some() && !has_licence(folder),
        Weight::ForTheList,
        "no file LICENSE: it has the text of the licence",
    );
    lack(
        credit.is_none() && asks_somebody(&plugin.manifest),
        Weight::ForTheList,
        "no `[credit]`: whom its data are from",
    );
    lack(
        EXAMPLES.contains(&id.as_str()),
        Weight::Hint,
        &format!(
            "`{id}` is the name of an example. People can have only one plugin with a name, so \
             take one that says what yours shows, such as `exchange-rates`"
        ),
    );
    lacks
}

/// Whether its author has chosen a site. The others belong to whoever types their addresses.
fn asks_somebody(manifest: &Manifest) -> bool {
    !Rights::of(manifest).sites.is_empty()
}

/// By exactly this name, as an archive needs it. A Mac would also open `license`.
fn has_licence(folder: &Path) -> bool {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files = files.filter(|file| file.file_type().is_ok_and(|its| its.is_file()));
    files.any(|file| file.file_name() == "LICENSE")
}

/// Has `program` draw every picture, even if some fail. Without `draws` it leaves out all of them and
/// the lines for Home: for the script of a stranger where nothing shuts it in.
pub fn check(program: &Path, plugin: &Plugin, draws: bool) -> Verdict {
    let mut problems = Vec::new();
    for text in missing_texts(plugin) {
        add(&mut problems, None, text);
    }
    for text in wrong_looks(plugin)
        .into_iter()
        .chain(wrong_settings(plugin))
    {
        add(&mut problems, None, text);
    }
    if draws {
        for text in wrong_loads(program, plugin) {
            add(&mut problems, None, text);
        }
    }
    let mut requests = sample_requests(plugin, &plugin.looks()).unwrap_or_else(|error| {
        add(&mut problems, None, error);
        Vec::new()
    });
    requests.retain(|_| draws);
    for (name, request) in &mut requests {
        leave_out_others(&mut request.plugin.texts, &request.locale.lang);
        let found = match draw_sample(program, plugin, request) {
            Ok((reply, _)) => reply.problems,
            Err(error) => vec![error.to_string()],
        };
        for text in found {
            add(&mut problems, Some(name), text);
        }
    }
    let home = match draws {
        true => check_summary(program, plugin, &mut problems),
        false => Vec::new(),
    };
    let id = &plugin.manifest.id;
    Verdict {
        home,
        ..Verdict::new(id, requests.len(), problems, hints(plugin))
    }
}

/// Keeps the texts in a language and in English, or the first ones if there are neither: another
/// language would hide that a text is missing. `texts` have the order of `layers`.
fn leave_out_others(texts: &mut Vec<(String, String)>, lang: &str) {
    let is_kept = |name: &str| name == "en" || base(name) == base(lang);
    let kept = texts.iter().filter(|(name, _)| is_kept(name)).count();
    texts.truncate(kept.max(1));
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

/// Settings of the samples that do not count, and defaults that look like the name of a text.
fn wrong_settings(plugin: &Plugin) -> Vec<String> {
    let defaults = plugin.manifest.settings.iter().filter_map(|setting| {
        let (key, default) = (&setting.key, setting.default.as_str()?);
        default.starts_with("t:").then(|| {
            format!("setting `{key}`: a default is not translated, so the user reads `{default}`")
        })
    });
    let samples = read_samples(plugin).flat_map(|(name, sample)| {
        let misfits = plugin.manifest.misfits(&sample.settings).into_iter();
        misfits.map(move |misfit| format!("sample `{name}`: {misfit}"))
    });
    defaults.chain(samples).collect()
}

/// Scripts that cannot be read or have no function `load`. None of them asks anything here.
fn wrong_loads(program: &Path, plugin: &Plugin) -> Vec<String> {
    let mut files = BTreeSet::new();
    let loads = plugin.manifest.loads();
    let loads = loads.filter(|load| files.insert(&load.file));
    let errors = loads.filter_map(|load| {
        let request = LoadRequest {
            file: load.file.clone(),
            code: load.code.to_string(),
            now: Timestamp::UNIX_EPOCH,
            context: Value::Null,
            answers: Vec::new(),
            secrets: Secrets::default(),
            only_looks: true,
        };
        let (_, step) = job::load::run(program, &request, &[]);
        Some(step.err()?.to_string()) // it names the file
    });
    errors.collect()
}

/// Sites that a script writes out and `sites` does not name. It could be a link in a comment.
fn unnamed_sites(manifest: &Manifest) -> BTreeSet<String> {
    let mut unnamed = BTreeSet::new();
    for load in manifest.loads() {
        for (start, _) in load.code.match_indices("https://") {
            let rest = &load.code[start..];
            let end = rest.find(|letter: char| {
                letter.is_whitespace() || matches!(letter, '"' | '\'' | '`' | '$' | '{' | ')' | '<')
            });
            let Ok(site) = Site::of(&rest[..end.unwrap_or(rest.len())]) else {
                continue;
            };
            if !manifest
                .sites
                .iter()
                .any(|its| its.covers(&site.host, site.port))
            {
                unnamed.insert(site.host);
            }
        }
    }
    unnamed
}

/// Without those that cannot be read: they are named already.
fn read_samples(plugin: &Plugin) -> impl Iterator<Item = (&String, Sample)> {
    let samples = plugin.samples.iter();
    samples.filter_map(|(name, json)| Some((name, read_sample(name, json).ok()?)))
}

/// What makes the plugin poorer on the phone, but not wrong.
fn hints(plugin: &Plugin) -> Vec<String> {
    let Manifest {
        name,
        about,
        another,
        looks,
        credit,
        settings,
        ..
    } = &*plugin.manifest;
    let lacks = [
        (about.is_none(), "no `about`: nobody reads what it shows"),
        (
            looks.is_none(),
            "no `looks`: it is always drawn in `calendar`; an empty list says that it is meant so",
        ),
        (
            credit.is_none() && asks_somebody(&plugin.manifest),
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
    let help = settings.iter().flat_map(|its| &its.help);
    let help = help.flat_map(Help::texts);
    let help = help.map(|text| {
        (
            text.strip_prefix("t:").unwrap_or("help"),
            Some(text),
            LONGEST_ABOUT,
        )
    });
    let long = texts
        .into_iter()
        .chain(help)
        .filter_map(|(field, text, most)| {
            let langs = plugin.texts.iter().map(|(lang, _)| lang.as_str());
            let texts = langs
                .chain(["en"])
                .filter_map(|lang| written(&plugin.texts, text?, lang));
            let longest = texts.map(|text| text.chars().count()).max()?;
            let hint = format!("`{field}` has {longest} letters, the pages show {most}");
            (longest > most).then_some(hint)
        });
    let lacks = lacks.map(|(_, hint)| hint.to_owned());
    let forms = plugin.texts.iter().flat_map(|(lang, json)| {
        let forms = missing_forms(lang, json).unwrap_or_default().into_iter();
        forms.map(move |(key, forms)| {
            let forms = forms.join(", ");
            format!("locales/{lang}.json: `{key}` lacks the plural forms {forms}")
        })
    });
    let sites = unnamed_sites(&plugin.manifest).into_iter();
    let sites = sites.map(|site| {
        format!("a script names {site}, and `sites` does not: `fetch` cannot reach it")
    });
    lacks.chain(long).chain(forms).chain(sites).collect()
}

/// Draws Home with the plugin's screen, once for each sample and language, and adds what is wrong
/// with `summary.txt`. Gives its lines in the languages of the plugin.
fn check_summary(program: &Path, plugin: &Plugin, problems: &mut Vec<Problem>) -> Vec<Lines> {
    let Some(summary) = &plugin.summary else {
        return Vec::new();
    };
    let home = &own()[0];
    let (name, day) = &home.samples[0];
    let day = read_sample(name, day).expect("the sample of Home is tested");
    let langs = langs_of(plugin);
    let mut home_lines = Vec::new();
    for (name, sample) in read_samples(plugin) {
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
                state: sample_state(&sample, lang),
                data: sample_data(plugin, &sample, lang, SIZES[0]),
                time_zone: None,
                imperial: None,
                place: None,
            }];
            let found = match run_job(program, &request) {
                Ok((reply, _)) => {
                    if langs.contains(lang) {
                        home_lines.push(Lines {
                            sample: name.clone(),
                            lang: (*lang).to_owned(),
                            lines: summary::lines(&request),
                        });
                    }
                    reply.problems
                }
                Err(error) => vec![error.to_string()],
            };
            for text in found {
                add(problems, Some(&format!("Home, {name}, {lang}")), text);
            }
        }
    }
    home_lines
}

/// Looks for the texts that the manifest names. English is enough: every language falls back to it.
fn missing_texts(plugin: &Plugin) -> Vec<String> {
    let plugin = &mut plugin.clone();
    plugin.texts = languages::layers(&plugin.texts, "en");
    leave_out_others(&mut plugin.texts, "en");
    let Manifest {
        name,
        about,
        another,
        actions,
        views,
        settings,
        ..
    } = &*plugin.manifest;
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
        let help = setting.help.iter().flat_map(Help::texts);
        help.for_each(|text| look(text, None));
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
