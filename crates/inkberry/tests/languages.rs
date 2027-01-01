//! What a plugin shows in a language that it has, lacks or has only in part, and whether texts of
//! other lengths fit. That the texts themselves are complete is tested in crates/core.

mod common;
#[path = "common/layout.rs"]
mod layout;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::{env, fs};

use inkberry::display::png;
use inkberry::job::draw::{draw, draw_with};
use inkberry::job::page_surface;
use inkberry::job::template::fill;
use inkberry::languages::{CLDR, LOCALES, layers};
use inkberry::plugins::{Plugin, SIZES, SMALL, built_in, own, read, read_sample, sample_request};
use inkberry::themes;
use inkberry_core::data::Place;
use inkberry_core::image::{Palette, dither};
use inkberry_core::job::{JobRequest, Part};
use layout::overlaps;
use serde_json::{Value, json};

fn texts(texts: &[(&str, Value)]) -> Vec<(String, String)> {
    let texts = texts.iter();
    texts
        .map(|(lang, json)| ((*lang).to_owned(), json.to_string()))
        .collect()
}

/// The page of a plugin with these texts, on a panel in the language `lang`.
fn shown(template: &str, plugin: &[(String, String)], lang: &str) -> String {
    let mut request = common::request(template);
    request.locale.lang = lang.to_owned();
    request.plugin.texts = layers(plugin, lang);
    let filled = fill(&request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html.replace('\u{a0}', " ")
}

#[test]
fn each_text_comes_from_the_first_language_that_has_it() {
    let half = texts(&[
        ("de", json!({ "a": "de", "b": "de", "c": "de", "d": "de" })),
        ("en", json!({ "a": "en", "b": "en", "c": "en" })),
        ("pt", json!({ "a": "pt", "b": "pt" })),
        ("pt-BR", json!({ "a": "pt-BR" })),
        ("fr", json!({ "d": "fr", "e": "fr" })),
    ]);
    let page = "{{ [t('a'), t('b'), t('c'), t('d'), t('e')]|join(' ') }}";
    for (lang, expected) in [
        ("pt-BR", "pt-BR pt en de fr"),
        ("pt", "pt pt en de fr"),
        ("fr", "en en en fr fr"),
        ("en", "en en en de fr"),
        ("tr", "en en en de fr"),
    ] {
        assert_eq!(shown(page, &half, lang), expected, "{lang}");
    }
}

/// Never a page in English with a Russian date.
#[test]
fn dates_and_numbers_have_the_language_of_the_page() {
    let page = "{{ t('day') }} {{ now|date('long') }} {{ 1.5|number(1) }} {{ ['a', 'b']|listed }} \
        {{ panel.language }} {{ panel.page_language }}";
    let english = texts(&[("en", json!({ "day": "Day" }))]);
    let russian = texts(&[
        ("en", json!({ "day": "Day" })),
        ("ru", json!({ "day": "День" })),
    ]);
    for (texts, lang, expected) in [
        (&english, "ru", "Day 29 December 1.5 a, b ru en"),
        (&russian, "ru", "День 29 декабря 1,5 a, b ru ru"),
        (&russian, "en", "Day 29 December 1.5 a, b en en"),
        // We do not speak this one yet, or never will.
        (&russian, "xx", "Day 29 December 1.5 a, b xx en"),
    ] {
        assert_eq!(shown(page, texts, lang), expected, "{lang}");
    }
    let page = "{{ now|date('long') }} {{ panel.page_language }}";
    assert_eq!(shown(page, &[], "ru"), "29 декабря ru", "it has no texts");
}

#[test]
fn capital_letters_follow_the_language() {
    let page = "{{ 'iIıİ'|upper }} {{ 'iIıİ'|lower }} {{ 'istanbul'|capitalize }}";
    let turkish = texts(&[("tr", json!({ "a": "a" }))]);
    assert_eq!(shown(page, &turkish, "tr"), "İIIİ iııi İstanbul");
    let english = shown(page, &[], "en");
    assert!(
        english.starts_with("IIIİ ") && english.ends_with(" Istanbul"),
        "{english}"
    );
}

/// Templates, summaries and scripts see the same settings of the panel, and nothing else.
#[test]
fn a_plugin_reads_the_settings_of_the_panel() {
    let mut request = common::request("{% for key, value in panel|items %}{{ key }} {% endfor %}");
    let keys = |request: &JobRequest| {
        let html = fill(request, &Value::Null).unwrap().html;
        html.split_whitespace()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    };
    let main = [
        "clock",
        "first_weekday",
        "language",
        "page_language",
        "place",
        "region",
        "time_zone",
        "units",
    ];
    let expected: BTreeSet<_> = main.map(str::to_owned).into();
    let mut seen = keys(&request);
    for size in ["width", "height", "color"] {
        assert!(seen.remove(size), "{size}");
    }
    assert_eq!(seen, expected);

    request.locale.region = Some("US".to_owned());
    request.locale.imperial = true;
    request.locale.twelve_hours = true;
    let berlin = Place {
        name: "Berlin".to_owned(),
        latitude: 52.52,
        longitude: 13.41,
        time_zone: "Europe/Berlin".to_owned(),
    };
    request.locale.place = Some(berlin);
    let page = "{{ panel.place.name }} {{ panel.place.latitude }} {{ panel.units }} \
        {{ panel.region }} {{ panel.time_zone }} {{ panel.first_weekday }}";
    request.plugin.template = page.to_owned();
    let expected = "Berlin 52.52 imperial US Europe/Berlin 7";
    let html = fill(&request, &Value::Null).unwrap().html;
    assert_eq!(html.replace("&#x2f;", "/"), expected);

    // On Home a plugin has its own place and units, as on its page.
    let part = Part {
        title: "Card".to_owned(),
        button: None,
        presses: 1,
        summary: Some(
            "{{ panel.place.name }} {{ panel.units }} {{ panel.clock }} {{ panel.width }}"
                .to_owned(),
        ),
        texts: Vec::new(),
        settings: Default::default(),
        state: Default::default(),
        data: Default::default(),
        place: Some(Place {
            name: "Tokyo".to_owned(),
            latitude: 35.68,
            longitude: 139.69,
            time_zone: "Asia/Tokyo".to_owned(),
        }),
        time_zone: Some("Asia/Tokyo".to_owned()),
        imperial: Some(false),
    };
    request.parts = vec![part];
    request.plugin.template = "{{ tiles[0].fact }}".to_owned();
    let filled = fill(&request, &Value::Null).unwrap();
    assert_eq!(filled.html.trim(), "Tokyo metric 12");

    // One that may not know its place does not get that of the panel.
    request.parts[0].place = None;
    let filled = fill(&request, &Value::Null).unwrap();
    assert_eq!(filled.html.trim(), "metric 12");
}

/// Changes a text around its values, which stay `{{like_this}}`.
fn around_values(text: &str, mut change: impl FnMut(&str) -> String) -> String {
    let mut parts = text.split("{{");
    let mut made = change(parts.next().unwrap());
    for part in parts {
        let (name, rest) = part.split_once("}}").unwrap();
        made += &format!("{{{{{name}}}}}{}", change(rest));
    }
    made
}

/// Every word becomes 40 percent longer: "Wednesday" "Wednesdaysday".
fn longer(text: &str) -> String {
    let long = |word: &str| {
        let letters: Vec<_> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let more = (letters.len() * 2).div_ceil(5);
        let end = word.trim_end_matches(|c: char| !c.is_alphabetic()).len();
        let more: String = letters[letters.len() - more..].iter().collect();
        format!("{}{more}{}", &word[..end], &word[end..])
    };
    around_values(text, |text| text.split_inclusive(' ').map(long).collect())
}

/// As many Chinese signs as such a text has: one for two letters.
fn chinese(text: &str) -> String {
    let mut signs = "面板显示今天的天气和日历请用手机打开设置选择语言地点"
        .chars()
        .cycle();
    let mut letters = 0;
    around_values(text, |text| {
        let mut made = String::new();
        for c in text.chars() {
            match c {
                ' ' => {}
                '.' => made.push('。'),
                ',' => made.push('，'),
                ':' => made.push('：'),
                '“' | '”' | '0'..='9' => made.push(c),
                _ => {
                    if letters % 2 == 0 {
                        made.extend(signs.next());
                    }
                    letters += 1;
                }
            }
        }
        made
    })
}

/// The JSON with every text changed.
fn changed(json: &str, change: &dyn Fn(&str) -> String) -> String {
    fn walk(json: &mut Value, change: &dyn Fn(&str) -> String) {
        match json {
            Value::Object(map) => map.values_mut().for_each(|json| walk(json, change)),
            Value::String(text) => *text = change(text),
            _ => {}
        }
    }
    let mut json = serde_json::from_str(json).unwrap();
    walk(&mut json, change);
    json.to_string()
}

/// The words of the program that a page can have beside those of the plugin: the weather, days and
/// months. They are changed in the finished page.
fn own_words() -> BTreeSet<String> {
    let words = RefCell::new(BTreeSet::new());
    for texts in [LOCALES, CLDR] {
        let (_, json) = texts.iter().find(|(lang, _)| *lang == "en").unwrap();
        changed(json, &|text| {
            let found = text.split(|c: char| !c.is_alphabetic());
            let found = found.filter(|word| word.len() > 2);
            words.borrow_mut().extend(found.map(str::to_owned));
            text.to_owned()
        });
    }
    words.into_inner()
}

/// Changes these words between the tags of the body.
fn change_words(html: &str, words: &BTreeSet<String>, change: &dyn Fn(&str) -> String) -> String {
    let (head, body) = html.split_once("<body").unwrap();
    let mut made = format!("{head}<body");
    for (i, part) in body.split('<').enumerate() {
        if i > 0 {
            made.push('<');
        }
        let (tag, text) = part.split_once('>').unwrap_or((part, ""));
        made += tag;
        if part.len() > tag.len() {
            made.push('>');
        }
        for piece in text.split_inclusive(|c: char| !c.is_alphabetic()) {
            let word = piece.trim_end_matches(|c: char| !c.is_alphabetic());
            match words.contains(word) {
                true => made += &(change(word) + &piece[word.len()..]),
                false => made += piece,
            }
        }
    }
    made
}

type Change<'a> = Option<&'a dyn Fn(&str) -> String>;

/// Draws every sample of our plugins and examples, Home and the notices in every look and shape, and
/// gives what does not fit. With a change of its texts the language is an invented one. The pictures go into the
/// folder `LOOK`, if it is set.
fn wrong_in(lang: &str, change: Change, twelve_hours: bool) -> Vec<String> {
    let words = own_words();
    let mut wrong = Vec::new();
    for (plugin, is_own) in own()
        .into_iter()
        .map(|plugin| (plugin, true))
        .chain(built_in().into_iter().map(|plugin| (plugin, false)))
        .chain(examples().map(|plugin| (plugin, false)))
    {
        let plugin = translated(plugin, lang, change);
        let sizes = SIZES.into_iter().chain(is_own.then_some(SMALL));
        for size in sizes {
            for theme in themes::names() {
                for (name, json) in &plugin.samples {
                    let sample = read_sample(name, json).unwrap();
                    let request =
                        sample_request(&plugin, &sample, theme, lang, size, Palette::Spectra6);
                    let photo = sample.photo.as_ref().map(|photo| {
                        let mut pictures = plugin.pictures.iter();
                        pictures.find(|(name, _)| name == photo).unwrap().1.to_vec()
                    });
                    let views = plugin.manifest.views.iter().cloned().map(Some);
                    let views: Vec<_> = views
                        .chain(plugin.manifest.views.is_empty().then_some(None))
                        .collect();
                    for view in views {
                        let mut request = request.clone();
                        request.view.clone_from(&view);
                        request.locale.twelve_hours = twelve_hours;
                        let what =
                            format!("{} {name} {view:?} {theme} {size:?}", plugin.manifest.id);
                        wrong.extend(wrong_on(&request, photo.clone(), &words, change, &what));
                    }
                }
            }
        }
    }
    wrong
}

fn examples() -> impl Iterator<Item = Plugin> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    [
        "countdown",
        "launches",
        "departures",
        "feed",
        "home-assistant",
    ]
    .map(|name| read(&folder.join(name)).unwrap())
    .into_iter()
}

fn translated(mut plugin: Plugin, lang: &str, change: Change) -> Plugin {
    let Some(change) = change else {
        return plugin;
    };
    let (_, english) = plugin.texts.iter().find(|(its, _)| its == "en").unwrap();
    let english = changed(english, change);
    plugin.texts = vec![(lang.to_owned(), english)];
    plugin
}

fn wrong_on(
    request: &JobRequest,
    photo: Option<Vec<u8>>,
    words: &BTreeSet<String>,
    change: Change,
    what: &str,
) -> Vec<String> {
    let filled = fill(request, &Value::Null).unwrap();
    if filled.html.trim().is_empty() {
        return Vec::new();
    }
    let html = change.map_or(filled.html.clone(), |change| {
        // The longest day and month instead of those of the samples.
        let html = filled.html.replace("Tuesday", "Wednesday");
        let html = html.replace("December", "September");
        change_words(&html, words, change)
    });
    let surface = page_surface(request);
    let lang = request.page_lang();
    let picture = draw_with(&html, &surface, lang, true, photo).unwrap();
    if let Ok(folder) = env::var("LOOK") {
        let name = what.replace(|c: char| !c.is_alphanumeric(), "-");
        let frame = dither(&picture.rgba, surface.width, surface.palette);
        fs::write(format!("{folder}/{lang}-{name}.png"), png(&frame)).unwrap();
    }
    let problems = [
        filled.problems,
        picture.problems,
        overlaps(&html, &surface, lang),
    ]
    .concat();
    let problems = problems.into_iter();
    problems.map(|its| format!("{what}: {its}")).collect()
}

#[test]
fn every_language_fits() {
    let langs = LOCALES.iter().map(|(lang, _)| wrong_in(lang, None, false));
    let wrong = langs.collect::<Vec<_>>().concat();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The longest words for the halves of a day, and those that stand before the hour.
#[test]
fn a_clock_of_12_hours_fits() {
    let langs = ["en", "es", "tr", "zh-Hans"];
    let wrong = langs.map(|lang| wrong_in(lang, None, true)).concat();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// German, Polish or Russian texts are often that long.
#[test]
fn texts_that_are_40_percent_longer_fit() {
    assert_eq!(
        longer("Wednesday, {{day}} days"),
        "Wednesdaysday, {{day}} daysys"
    );
    let wrong = wrong_in("en", Some(&longer), false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn chinese_texts_fit() {
    assert_eq!(chinese("Open {{name}}, now."), "面板{{name}}，显示。");
    let wrong = wrong_in("zh-Hans", Some(&chinese), false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// On a panel in any language.
fn drawn(style: &str, text: &str) -> Vec<u8> {
    let page = format!("<p style=\"margin: 0; font-size: 20px; {style}\">{text}</p>");
    let request = common::request(&page);
    let html = fill(&request, &Value::Null).unwrap().html;
    let picture = draw(&html, &request.surface, "en", true).unwrap();
    assert_eq!(picture.problems, [""; 0], "{text}");
    picture.rgba
}

#[test]
fn chinese_titles_are_drawn() {
    assert!(drawn("", "生日") != drawn("", "…"));
    assert!(drawn("", "生日") != drawn("", "生月"));
}

/// Between any two signs, but no line begins with a comma or ends with an opening bracket.
#[test]
fn chinese_lines_break() {
    let four_wide = "width: 85px";
    for (text, lines) in [
        ("今天天气很好", "今天天气<br>很好"),
        ("今天天气，很好", "今天天<br>气，很好"),
        ("今天天（气）", "今天天<br>（气）"),
    ] {
        assert!(drawn(four_wide, text) == drawn(four_wide, lines), "{text}");
    }
    let cut = "width: 85px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap";
    assert!(drawn(cut, "今天天气很好") == drawn("", "今天天…"));
}
