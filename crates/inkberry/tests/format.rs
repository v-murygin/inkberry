//! The documents for those who write plugins name everything that the program takes. `themes` looks
//! after the parts and colours.

use inkberry_core::manifest::Manifest;

const FORMAT: &str = include_str!("../../../docs/plugins/reference.md");
const THEMES: &str = include_str!("../../../docs/plugins/themes.md");

/// Whether `word` stands in the text and not only as a part of a longer one.
fn has_word(text: &str, word: &str) -> bool {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '-';
    text.match_indices(word).any(|(start, _)| {
        !text[..start].ends_with(is_part) && !text[start + word.len()..].starts_with(is_part)
    })
}

/// What stands between backticks.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// What a message like "unknown field `x`, expected one of `a`, `b`" offers.
fn offered(manifest: &str) -> Vec<String> {
    let error = Manifest::parse(manifest).unwrap_err();
    let (_, offer) = error.split_once(", expected ").expect(&error);
    let offer = offer.split(", in `").next().unwrap();
    quoted(offer).map(str::to_owned).collect()
}

#[test]
fn the_format_is_complete() {
    for (table, some) in [
        ("", "category"),
        ("later = { zzz = 1 }", "from"),
        ("photos = { zzz = 1 }", "profile"),
        ("[credit]", "licence_url"),
        ("[[settings]]", "pictures"),
        ("[[sources]]", "every"),
        ("[[input]]", "takes_over"),
        ("[[action]]", "does"),
    ] {
        let keys = offered(&format!("{table}\nzzz = 1"));
        assert!(keys.iter().any(|key| key == some), "{table}: {keys:?}");
        for key in keys {
            let is_there =
                has_word(FORMAT, &format!("{key} =")) || FORMAT.contains(&format!("[{key}]"));
            assert!(is_there, "{table} {key}");
        }
    }
    let base = "id = \"a\"\napi = 1\nname = \"A\"\nupdate = \"1h\"\n";
    for (line, some) in [
        ("category = \"zzz\"", "entertainment"),
        ("uses = [\"zzz\"]", "photos"),
        ("[[settings]]\nkey = \"a\"\ntype = \"zzz\"", "date"),
        ("[[settings]]\nkey = \"a\"\nneeds = \"zzz\"", "color"),
        ("[[sources]]\nname = \"a\"\nformat = \"zzz\"", "calendar"),
        ("[[input]]\nkey = \"a\"\ntype = \"zzz\"", "list"),
        ("[[action]]\nid = \"a\"\ndoes = \"zzz\"", "clear"),
    ] {
        let words = offered(&format!("{base}{line}"));
        assert!(words.iter().any(|word| word == some), "{line}: {words:?}");
        for word in words {
            assert!(has_word(FORMAT, &word), "{line} {word}");
        }
    }

    let source = include_str!("../src/job/template.rs");
    let names = |call: &str| {
        let names = source
            .split(call)
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap());
        names.collect::<Vec<_>>()
    };
    let both = [FORMAT, THEMES].concat();
    let filters = names("add_filter(\"");
    assert!(filters.len() > 15);
    for filter in filters {
        let is_there = both.split('|').any(|rest| {
            let rest = rest.strip_prefix(filter);
            rest.is_some_and(|rest| {
                !rest.starts_with(|next: char| next.is_alphanumeric() || next == '_')
            })
        });
        assert!(
            is_there || both.contains(&format!("`{filter}`")),
            "{filter}"
        );
    }
    let functions = names("add_function(\"");
    assert_eq!(functions.len(), 4);
    for function in functions {
        let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
        let call = format!("{function}(");
        let mut calls = FORMAT.match_indices(&call).map(|(at, _)| at);
        assert!(
            calls.any(|at| !FORMAT[..at].ends_with(is_part)),
            "{function}"
        );
    }
}
