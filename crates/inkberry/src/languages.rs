//! The one list of languages.

/// Embeds the language files of a folder in the repository, as pairs of language and JSON.
macro_rules! texts {
    ($folder:literal) => {
        &[("en", texts!($folder, "en")), ("ru", texts!($folder, "ru"))]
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

/// The program's own texts.
pub const LOCALES: &[(&str, &str)] = texts!("locales");

/// The texts for one page: the chosen language first, then English, then any other.
pub fn layers(texts: &[(impl AsRef<str>, impl AsRef<str>)], lang: &str) -> Vec<(String, String)> {
    let texts = texts
        .iter()
        .map(|(name, json)| (name.as_ref(), json.as_ref()));
    let mut texts: Vec<_> = texts.collect();
    texts.sort_by_key(|&(name, _)| (name != lang, name != "en"));
    let texts = texts.into_iter();
    texts
        .map(|(name, json)| (name.to_owned(), json.to_owned()))
        .collect()
}
