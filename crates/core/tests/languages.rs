//! Every language file of the repository, also those of languages that are not offered yet: which
//! texts are missing, too many, or do not fit those of English.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use icu_locale_core::LanguageIdentifier;
use icu_plurals::{PluralCategory, PluralRules};
use serde_json::{Value, json};

const FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The texts by their full names, like "buttons.next".
fn texts(json: &Value) -> BTreeMap<String, String> {
    fn add(name: &str, json: &Value, texts: &mut BTreeMap<String, String>) {
        match json {
            Value::Object(map) => {
                for (key, json) in map {
                    let dot = if name.is_empty() { "" } else { "." };
                    add(&format!("{name}{dot}{key}"), json, texts);
                }
            }
            json => {
                let text = json.as_str().unwrap_or_else(|| panic!("{name} is no text"));
                texts.insert(name.to_owned(), text.to_owned());
            }
        }
    }
    let mut found = BTreeMap::new();
    add("", json, &mut found);
    found
}

/// "days" of "days_one", if there is "days_other" too. "too_many" is a name.
fn counted<'a>(name: &'a str, all: &BTreeMap<String, String>) -> Option<&'a str> {
    let (stem, form) = name.rsplit_once('_')?;
    let is_form = FORMS.contains(&form) && all.contains_key(&format!("{stem}_other"));
    is_form.then_some(stem)
}

fn rules(lang: &str) -> PluralRules {
    let lang: LanguageIdentifier = lang.parse().unwrap();
    PluralRules::try_new_cardinal(lang.into()).unwrap()
}

/// Whether the form "one" stands for 1 alone, so that its text can do without the number. In
/// Russian it is also that of 21, in French that of 0.
fn one_is_one(lang: &str) -> bool {
    let rules = rules(lang);
    [0_u32, 21, 101]
        .iter()
        .all(|&count| rules.category_for(count) != PluralCategory::One)
}

fn forms(lang: &str) -> Vec<&'static str> {
    let rules = rules(lang);
    let forms = rules.categories().map(|form| format!("{form:?}"));
    let forms: Vec<_> = forms.map(|form| form.to_lowercase()).collect();
    let known = FORMS.into_iter();
    known
        .filter(|form| forms.contains(&(*form).to_owned()))
        .collect()
}

fn placeholders(text: &str) -> BTreeSet<&str> {
    let parts = text.split("{{").skip(1);
    parts
        .map(|part| part.split_once("}}").map_or(part, |(name, _)| name.trim()))
        .collect()
}

/// What is wrong with the texts of a language, compared with English.
fn problems(lang: &str, english: &Value, other: &Value) -> Vec<String> {
    let (english, other) = (texts(english), texts(other));
    // By the name that it must have, the English text to compare it with.
    let mut expected = BTreeMap::new();
    for (name, text) in &english {
        match counted(name, &english) {
            None => {
                expected.insert(name.clone(), text);
            }
            Some(stem) if name.ends_with("_other") => {
                for form in forms(lang) {
                    expected.insert(format!("{stem}_{form}"), text);
                }
            }
            Some(_) => {}
        }
    }

    let mut problems = Vec::new();
    for (name, english) in &expected {
        let Some(text) = other.get(name) else {
            problems.push(format!("{name} is missing"));
            continue;
        };
        let (wanted, found) = (placeholders(english), placeholders(text));
        for name_of_value in found.difference(&wanted) {
            problems.push(format!(
                "{name} has {{{{{name_of_value}}}}}, which English has not"
            ));
        }
        for name_of_value in wanted.difference(&found) {
            // "One day" needs no number.
            let is_said = *name_of_value == "count" && name.ends_with("_one") && one_is_one(lang);
            if !is_said {
                problems.push(format!("{name} lacks {{{{{name_of_value}}}}}"));
            }
        }
        if text.trim().is_empty() && !english.trim().is_empty() {
            problems.push(format!("{name} is empty"));
        }
    }
    let superfluous = other.keys().filter(|name| !expected.contains_key(*name));
    problems.extend(superfluous.map(|name| format!("{name} is too much")));
    problems
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).unwrap_or_else(|_| panic!("{folder:?} is not there"));
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| !name.starts_with('.')).collect();
    names.sort();
    names
}

/// The codes of the languages that a folder has.
fn languages(folder: &Path) -> Vec<String> {
    let names = names(folder).into_iter();
    names
        .filter_map(|name| Some(name.strip_suffix(".json")?.to_owned()))
        .collect()
}

fn read(folder: &Path, lang: &str) -> Value {
    let file = folder.join(format!("{lang}.json"));
    let json = fs::read_to_string(&file).unwrap();
    serde_json::from_str(&json).unwrap_or_else(|error| panic!("{file:?}: {error}"))
}

/// The folders of the program itself. A language needs a file in each of them.
fn own_folders() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("locales")];
    for (folder, inside) in [
        ("crates/inkberry/own", "locales"),
        ("crates/inkberry/pages/locales", ""),
    ] {
        for name in names(&root().join(folder)) {
            let mut its = Path::new(folder).join(name);
            its.extend((!inside.is_empty()).then_some(inside));
            if root().join(&its).is_dir() {
                folders.push(its);
            }
        }
    }
    folders
}

/// Of the built-in plugins and of our examples.
fn plugin_folders() -> Vec<PathBuf> {
    let plugins = ["plugins", "examples"].map(|folder| {
        let names = names(&root().join(folder)).into_iter();
        names.map(move |name| Path::new(folder).join(name).join("locales"))
    });
    let folders = plugins.into_iter().flatten();
    folders
        .filter(|folder| root().join(folder).is_dir())
        .collect()
}

#[test]
fn every_language_says_what_english_says() {
    let mut found = Vec::new();
    let folders = [own_folders(), plugin_folders()].concat();
    let langs = folders
        .iter()
        .flat_map(|folder| languages(&root().join(folder)));
    let langs: BTreeSet<_> = langs.collect();
    for lang in &langs {
        for folder in &folders {
            if !root().join(folder).join(format!("{lang}.json")).is_file() {
                found.push(format!("{}/{lang}.json is missing", folder.display()));
            }
        }
    }
    for folder in folders {
        let path = root().join(&folder);
        let english = read(&path, "en");
        for lang in languages(&path) {
            let problems = problems(&lang, &english, &read(&path, &lang)).into_iter();
            found.extend(problems.map(|its| format!("{}/{lang}.json: {its}", folder.display())));
        }
    }
    assert!(found.is_empty(), "\n{}\n", found.join("\n"));
}

/// `tools/cldr` writes these files.
#[test]
fn every_language_has_the_same_dates_and_numbers() {
    let folder = root().join("locales/cldr");
    let english: Vec<_> = texts(&read(&folder, "en")).into_keys().collect();
    for lang in languages(&folder) {
        for name in &english {
            let texts = texts(&read(&folder, &lang));
            let forms = forms(&lang);
            let is_there = texts.contains_key(name)
                || forms
                    .iter()
                    .all(|form| texts.contains_key(&format!("{name}_{form}")));
            assert!(is_there, "{lang}: {name}");
        }
    }
}

#[test]
fn plural_forms_are_those_of_the_language() {
    for (langs, expected) in [
        (&["en", "de", "nl", "tr"][..], &["one", "other"][..]),
        (&["es", "fr", "it", "pt-BR"], &["one", "many", "other"]),
        (&["pl", "ru"], &["one", "few", "many", "other"]),
        (&["zh-Hans"], &["other"]),
    ] {
        for lang in langs {
            assert_eq!(forms(lang), expected, "{lang}");
        }
    }
}

#[test]
fn faults_are_named() {
    let english = json!({
        "hello": "Hello, {{name}}",
        "bye": "Bye",
        "days_one": "{{count}} day in {{place}}",
        "days_other": "{{count}} days in {{place}}",
    });
    let polish = json!({
        "hello": "{{imię}}",
        "bye": "",
        "thanks": "Dziękuję",
        "days_one": "jeden dzień: {{place}}",
        "days_few": "{{count}} dni",
        "days_other": "dnia: {{place}}",
    });
    assert_eq!(
        problems("pl", &english, &polish),
        [
            "bye is empty",
            "days_few lacks {{place}}",
            "days_many is missing",
            "days_other lacks {{count}}",
            "hello has {{imię}}, which English has not",
            "hello lacks {{name}}",
            "thanks is too much",
        ]
    );
    let russian = json!({
        "hello": "{{name}}",
        "bye": "Пока",
        "days_one": "день: {{place}}",
        "days_few": "{{count}} {{place}}",
        "days_many": "{{count}} {{place}}",
        "days_other": "{{count}} {{place}}",
    });
    assert_eq!(
        problems("ru", &english, &russian),
        ["days_one lacks {{count}}"]
    );
    let chinese = json!({ "hello": "{{name}}", "bye": "再见", "days_one": "", "days_other": "{{count}} {{place}}" });
    assert_eq!(
        problems("zh-Hans", &english, &chinese),
        ["days_one is too much"]
    );
    assert_eq!(problems("en", &english, &english), [""; 0]);
}
