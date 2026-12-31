//! The one list of languages.

/// Embeds the language files of a folder in the repository, as pairs of language and JSON. A
/// language in this list is offered to everybody, so its texts have to be complete. English comes
/// first, the others in the order of their codes.
macro_rules! texts {
    ($folder:literal) => {
        &[
            ("en", texts!($folder, "en")),
            ("de", texts!($folder, "de")),
            ("es", texts!($folder, "es")),
            ("fr", texts!($folder, "fr")),
            ("it", texts!($folder, "it")),
            ("nl", texts!($folder, "nl")),
            ("pl", texts!($folder, "pl")),
            ("pt-BR", texts!($folder, "pt-BR")),
            ("ru", texts!($folder, "ru")),
            ("tr", texts!($folder, "tr")),
            ("zh-Hans", texts!($folder, "zh-Hans")),
        ]
    };
    ($folder:literal, $lang:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../",
            $folder,
            "/",
            $lang,
            ".json"
        ))
    };
}

pub(crate) use texts;

use inkberry_core::i18n::{Formats, Locale};

/// The program's own texts.
pub const LOCALES: &[(&str, &str)] = texts!("locales");
/// How each language writes dates, numbers and lists. `tools/cldr` makes these files.
pub const CLDR: &[(&str, &str)] = texts!("locales/cldr");

/// The texts for one page: the chosen language, the same one of another country, English, and then
/// the others in the order of their codes.
pub fn layers(texts: &[(impl AsRef<str>, impl AsRef<str>)], lang: &str) -> Vec<(String, String)> {
    let texts = texts
        .iter()
        .map(|(name, json)| (name.as_ref(), json.as_ref()));
    let mut texts: Vec<_> = texts.collect();
    texts.sort_by_key(|&(name, _)| (distance(name, lang), name));
    let texts = texts.into_iter();
    texts
        .map(|(name, json)| (name.to_owned(), json.to_owned()))
        .collect()
}

/// Leaves out the languages that `layers` puts behind English. Without English it leaves all.
pub(crate) fn leave_out(texts: &mut Vec<(String, String)>, lang: &str) {
    if texts.iter().any(|(name, _)| name == "en") {
        texts.retain(|(name, _)| distance(name, lang) <= distance("en", lang));
    }
}

fn distance(name: &str, lang: &str) -> u8 {
    match name {
        _ if name == lang => 0,
        _ if base(name) == base(lang) => 1,
        "en" => 2,
        _ => 3,
    }
}

/// "pt" of "pt-BR".
pub fn base(lang: &str) -> &str {
    lang.split_once('-').map_or(lang, |(base, _)| base)
}

/// The program's own texts with those of CLDR, in this language or, if the program does not speak
/// it, in English.
pub fn own_layers(lang: &str) -> Vec<(String, String)> {
    let all: Vec<_> = LOCALES.iter().chain(CLDR).copied().collect();
    let mut layers = layers(&all, lang);
    layers.truncate(2);
    layers
}

/// Dates, numbers and lists for a page on the phone, which shows times of its own.
pub fn formats(lang: &str, twelve_hours: bool) -> Formats {
    let locale = Locale {
        lang: lang.to_owned(),
        region: None,
        time_zone: "UTC".to_owned(),
        imperial: false,
        twelve_hours,
        place: None,
    };
    Formats::new(&own_layers(lang), &locale).expect("the program's texts are tested")
}
