//! Home and the notices: what they say, that all of it fits, and that a phone can read the code.

#[path = "common/layout.rs"]
mod layout;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use inkberry::check::check;
use inkberry::job::draw::draw;
use inkberry::job::template::fill;
use inkberry::job::{page_surface, run_job};
use inkberry::languages::LOCALES;
use inkberry::plugins::{
    Plugin, SIZES, SMALL, all, home_data, notice_data, open, open_beside, own, read_sample,
    sample_request,
};
use inkberry::run::Door;
use inkberry::themes::{self, THEMES};
use inkberry_core::Map;
use inkberry_core::app::{Missing, Notice};
use inkberry_core::data::Sample;
use inkberry_core::image::{Palette, dither};
use inkberry_core::job::{JobRequest, Part};
use inkberry_core::panel::known;
use inkberry_core::settings::{Margins, Turn};
use layout::overlaps;
use qrcode::{Color, EcLevel, QrCode};
use serde_json::{Value, json};

const PROGRAM: &str = env!("CARGO_BIN_EXE_inkberry");
const PALETTES: [Palette; 2] = [Palette::Spectra6, Palette::Mono];
const ADDRESS: &str = "192.0.2.10:8080";
/// With a full address behind the longest usual names of a board.
const NAMES: [&str; 2] = ["inkberry", "raspberrypi-in-the-kitchen"];
const NOTICES: [Notice; 7] = [
    Notice::Start,
    Notice::NoClock,
    Notice::NoData,
    Notice::Unset(Missing {
        place: true,
        calendars: false,
    }),
    Notice::Unset(Missing {
        place: false,
        calendars: true,
    }),
    Notice::Unset(Missing {
        place: true,
        calendars: true,
    }),
    Notice::Broken,
];

fn door() -> Door {
    Door {
        address: Some(ADDRESS.to_owned()),
        name: NAMES[0].to_owned(),
        code: "48392071".to_owned(),
    }
}

fn plugin(id: &str) -> Plugin {
    let mut own = own().into_iter();
    own.find(|plugin| plugin.manifest.id == id).unwrap()
}

fn sample(data: Map, parts: Vec<Part>) -> Sample {
    Sample {
        now: "2026-12-29T07:10:00Z".parse().unwrap(),
        time_zone: "Europe/Berlin".to_owned(),
        data,
        settings: Map::new(),
        state: Map::new(),
        words: Default::default(),
        photo: None,
        parts,
    }
}

fn part(title: &str, summary: Option<&str>) -> Part {
    Part {
        title: title.to_owned(),
        button: None,
        presses: 0,
        summary: summary.map(str::to_owned),
        texts: Vec::new(),
        settings: Map::new(),
        state: Map::new(),
        data: Map::new(),
        place: None,
        time_zone: None,
        imperial: None,
    }
}

/// Every screen of a full list with the largest summary, language and state that a plugin can have.
/// What takes more is drawn again with the titles alone, for which `run` has a test.
#[test]
fn home_comes_with_forty_screens() {
    let part = |number: usize| {
        let title = format!("Screen {number}");
        let line = "{{ t('word') }} {{ state.all|length }}\n";
        let summary = line.to_owned() + &"{{ state.n }} ".repeat((4096 - line.len()) / 14);
        assert!(summary.len() > 4080);
        let words = json!({ "word": "Words", "rest": "w".repeat(64_000) });
        Part {
            texts: vec![("en".to_owned(), words.to_string())],
            state: Map::from_iter([
                ("all".to_owned(), "s".repeat(64_000).into()),
                ("n".to_owned(), 7.into()),
            ]),
            ..self::part(&title, Some(&summary))
        }
    };
    let home = plugin("home");
    let sample = sample(home_data(&door(), Some("A")), (1..=40).map(part).collect());
    let look = THEMES[0].name;
    let request = sample_request(&home, &sample, look, "en", (800, 480), Palette::Spectra6);
    let filled = fill(&request, &Value::Null).unwrap();
    assert!(filled.html.contains("Words 64000"));
    let (reply, picture) = run_job(Path::new(PROGRAM), &request).unwrap();
    assert_eq!(reply.problems, [""; 0]);
    assert_eq!(picture.len(), 800 * 480);
}

/// Gives the buttons after the first one to the first parts, as Home does.
fn with_buttons(mut parts: Vec<Part>, buttons: usize) -> Vec<Part> {
    for (i, part) in parts.iter_mut().enumerate() {
        part.presses = i + 1;
        let names = ["B", "C", "D", "E"].into_iter().take(buttons - 1);
        part.button = names.map(str::to_owned).nth(i);
    }
    parts
}

fn parts() -> Vec<Part> {
    let parts = [
        ("Today", "10:00\nDentist"),
        ("Погода", "7°\nRain from 12:00 to 20:00"),
        ("Calendar", "3\nevents this week"),
        ("Tasks", "5\nleft"),
        ("Photos", "24\nphotos"),
    ];
    with_buttons(parts.map(|(title, text)| part(title, Some(text))).into(), 4)
}

fn many(count: usize) -> Vec<Part> {
    let parts = parts().into_iter().cycle().take(count).enumerate();
    let numbered = parts.map(|(i, part)| Part {
        title: format!("{} {}", part.title, i + 1),
        ..part
    });
    with_buttons(numbered.collect(), 4)
}

fn home(parts: &[Part], theme: &str, lang: &str, size: (u32, u32), palette: Palette) -> JobRequest {
    let sample = sample(home_data(&door(), Some("A")), parts.to_vec());
    sample_request(&plugin("home"), &sample, theme, lang, size, palette)
}

/// `chosen`: whether someone has chosen the language, which ends the first setup.
fn notice(notice: Notice, door: &Door, chosen: bool, lang: &str, size: (u32, u32)) -> JobRequest {
    let sample = sample(notice_data(notice, door, Some("Bus"), !chosen), Vec::new());
    sample_request(
        &plugin("notice"),
        &sample,
        "colour",
        lang,
        size,
        Palette::Spectra6,
    )
}

/// The request in every theme and palette.
fn in_every_look(request: &JobRequest) -> Vec<JobRequest> {
    let plugin = plugin(&request.plugin.id);
    let mut looks = Vec::new();
    for theme in themes::names() {
        for palette in PALETTES {
            let mut look = request.clone();
            look.plugin = plugin.text(&request.locale.lang, theme);
            look.theme = theme.to_owned();
            look.surface.palette = palette;
            looks.push(look);
        }
    }
    looks
}

/// The same in black and white only, where a test is about sizes and many of them.
fn in_every_theme(request: &JobRequest) -> Vec<JobRequest> {
    let mut looks = in_every_look(request);
    looks.retain(|look| look.surface.palette == Palette::Mono);
    looks
}

/// Home with these screens in every look, language and size, also on a small panel.
fn everywhere(parts: &[Part]) -> Vec<JobRequest> {
    let mut requests = Vec::new();
    for size in SIZES.into_iter().chain([SMALL]) {
        for (lang, _) in LOCALES {
            let request = home(parts, "colour", lang, size, Palette::Mono);
            requests.extend(in_every_look(&request));
        }
    }
    requests
}

fn page(request: &JobRequest) -> String {
    fill(request, &Value::Null).unwrap().html
}

/// What one reads, without the drawings and the tags.
fn words(request: &JobRequest) -> String {
    let page = page(request);
    let (_, body) = page.split_once("<body").unwrap();
    let texts = body.split('<').filter_map(|tag| tag.split_once('>'));
    let texts: Vec<_> = texts.map(|(_, text)| text.trim()).collect();
    let texts = texts.join(" ").replace('\u{200b}', "");
    texts.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Everything that goes wrong when the page is filled and drawn, and the texts that overlap.
fn problems(request: &JobRequest) -> Vec<String> {
    let filled = fill(request, &Value::Null).unwrap();
    let surface = page_surface(request);
    let picture = draw(&filled.html, &surface, &request.locale.lang, true).unwrap();
    let overlaps = overlaps(&filled.html, &surface, &request.locale.lang);
    [filled.problems, picture.problems, overlaps].concat()
}

fn assert_fine(requests: &[JobRequest], what: &str) {
    for request in requests {
        let (theme, lang, surface) = (&request.theme, &request.locale.lang, &request.surface);
        let problems = problems(request);
        assert_eq!(problems, [""; 0], "{what} {theme} {lang} {surface:?}");
    }
}

fn expected_code() -> (usize, Vec<bool>) {
    let url = format!("http://{ADDRESS}/c/48392071");
    let code = QrCode::with_error_correction_level(url, EcLevel::M).unwrap();
    let dark = code
        .to_colors()
        .into_iter()
        .map(|color| color == Color::Dark);
    (code.width(), dark.collect())
}

/// Looks on the panel for the code with 4 white modules around it, every pixel of each module right.
/// Gives the size of a module in pixels.
fn scan(request: &JobRequest) -> Option<usize> {
    const BLACK: u8 = 0;
    const WHITE: u8 = 1;
    const MARGIN: usize = 4;
    let surface = page_surface(request);
    let rgba = draw(&page(request), &surface, "en", false).unwrap().rgba;
    let width = surface.width as usize;
    let pixels = dither(&rgba, surface.width, surface.palette).pixels;
    let height = pixels.len() / width;
    let (size, dark) = expected_code();

    let is_code = |left: usize, top: usize, module: usize| {
        let (margin, whole) = (MARGIN * module, (size + 2 * MARGIN) * module);
        if left < margin || top < margin {
            return false;
        }
        let (left, top) = (left - margin, top - margin);
        if left + whole > width || top + whole > height {
            return false;
        }
        (0..whole).all(|y| {
            (0..whole).all(|x| {
                let (column, row) = (x / module, y / module);
                let inside = |at| (MARGIN..MARGIN + size).contains(&at);
                let is_dark =
                    inside(column) && inside(row) && dark[(row - MARGIN) * size + column - MARGIN];
                pixels[(top + y) * width + left + x] == if is_dark { BLACK } else { WHITE }
            })
        })
    };
    // The top left corner of the code is the start of a black line that is 7 modules long.
    (0..pixels.len()).find_map(|at| {
        if at % width == 0 || pixels[at - 1] != WHITE || pixels[at] != BLACK {
            return None;
        }
        let row = &pixels[at..(at / width + 1) * width];
        let line = row.iter().take_while(|&&pixel| pixel == BLACK).count();
        (line % 7 == 0 && is_code(at % width, at / width, line / 7)).then_some(line / 7)
    })
}

#[test]
fn home_in_words() {
    for (lang, date, others) in [
        ("en", ["Tuesday", "29", "December"], ["Or open", "Code"]),
        ("ru", ["Вторник", "29", "декабря"], ["Или откройте", "Код"]),
    ] {
        for size in [SIZES[0], SIZES[1]] {
            let request = home(&parts(), "colour", lang, size, Palette::Spectra6);
            for request in in_every_look(&request) {
                let words = words(&request);
                let texts = date.iter().chain(&others).chain(&[
                    "Today",
                    "10:00",
                    "Dentist",
                    "Погода",
                    "7°",
                    "Rain from 12:00 to 20:00",
                    "Calendar",
                    "Tasks",
                    "A×4",
                    "Photos",
                    "A×5",
                    ADDRESS,
                    "inkberry.local:8080",
                    "4839 2071",
                ]);
                for text in texts {
                    assert!(words.contains(text), "{} {text}: {words}", request.theme);
                }
                assert!(!words.contains("A×3"), "D opens it: {words}");
                assert!(!words.contains("08:10"), "Home shows no time: {words}");
            }
        }
    }
}

#[test]
fn home_from_one_to_twelve_screens() {
    for (count, more) in [
        (1, ""),
        (2, ""),
        (3, ""),
        (4, ""),
        (5, ""),
        (6, ""),
        (7, ""),
        (8, ""),
        (9, "1 more"),
        (12, "4 more"),
    ] {
        let parts = many(count);
        let requests = everywhere(&parts);
        assert_fine(&requests, &format!("{count} screens"));
        for request in &requests {
            if (request.surface.width, request.surface.height) == SMALL {
                continue;
            }
            let words = words(request);
            let shown = parts.iter().filter(|part| words.contains(&part.title));
            assert!(shown.count() >= count.min(8), "{count}: {words}");
            if request.locale.lang == "en" {
                assert_eq!(words.contains(" more"), count > 8, "{count}: {words}");
                assert!(words.contains(more), "{count}: {words}");
            }
        }
    }
}

#[test]
fn home_without_buttons_names_none() {
    let mut parts = many(6);
    for part in &mut parts {
        (part.button, part.presses) = (None, 0);
    }
    let mut request = home(&parts, "colour", "en", SIZES[0], Palette::Spectra6);
    request.data = home_data(&door(), None);
    request.line.clear();
    for request in in_every_look(&request) {
        assert!(!words(&request).contains('×'), "{}", request.theme);
        assert_fine(&[request], "no buttons");
    }
}

#[test]
fn long_names_do_not_break_home() {
    let words = "Donaudampfschifffahrtsgesellschaftskapitän ".repeat(2)[..61].to_owned();
    assert_eq!(words.chars().count(), 60);
    let word = "Щ".repeat(60);
    for text in [words, word] {
        for summary in [
            Some(format!("{text}\n{text}")),
            Some(format!("7°\n{text}")),
            None,
        ] {
            for count in [1, 2, 5, 8] {
                let parts = vec![part(&text, summary.as_deref()); count];
                let mut requests = everywhere(&with_buttons(parts, 5));
                for request in &mut requests {
                    request.line.push(("E".to_owned(), text.clone()));
                    let mut door = door();
                    (door.address, door.name) =
                        (Some("192.168.178.123:18080".into()), NAMES[1].into());
                    request.data = home_data(&door, Some("A"));
                }
                assert_fine(&requests, &format!("{count} of {text}"));
            }
        }
    }
}

/// The longest time that a language has is still a figure and not a text, and a text is still none.
#[test]
fn home_writes_times_of_12_hours_as_large_as_others() {
    let summary = "{{ '2026-12-29T09:45:00Z'|time }}\nDentist";
    let mut requests = everywhere(&[part("Today", Some(summary))]);
    let texts = everywhere(&[part("Note", Some("Back at 8"))]);
    for (request, mut text) in requests.iter_mut().zip(texts) {
        let page_before = page(&text);
        for request in [&mut *request, &mut text] {
            request.locale.twelve_hours = true;
        }
        assert!(!page(request).contains("fact words"), "{}", request.theme);
        assert!(page(&text) == page_before, "{}", text.theme);
    }
    assert!(page(&requests[0]).contains("10:45\u{202f}AM"));
    assert_fine(&requests, "12 hours");
}

/// Without its end nobody knows which half of the day it is.
#[test]
fn a_small_home_never_cuts_a_time() {
    let summary = "{{ '2026-12-29T09:45:00Z'|time }}\nDentist";
    for (lang, _) in LOCALES {
        let parts = [part("Calendar", Some(summary))];
        let mut request = home(&parts, "colour", lang, SMALL, Palette::Mono);
        request.locale.twelve_hours = true;
        let page = page(&request);
        let drawn = |page: &str| {
            let picture = draw(page, &page_surface(&request), lang, false).unwrap();
            picture.rgba
        };
        let without = page.replace("text-overflow: ellipsis", "");
        assert!(drawn(&page) == drawn(&without), "{lang}");
    }
}

#[test]
fn home_without_a_network_says_so() {
    for (lang, texts) in [
        ("en", ["No network", "router", "old name and password"]),
        ("ru", ["Нет сети", "роутер", "старые имя и пароль"]),
    ] {
        for size in SIZES.into_iter().chain([SMALL]) {
            let mut request = home(&many(8), "colour", lang, size, Palette::Spectra6);
            let door = Door {
                address: None,
                ..door()
            };
            request.data = home_data(&door, Some("A"));
            for request in in_every_look(&request) {
                let words = words(&request);
                for text in texts {
                    assert!(words.contains(text), "{words}");
                }
                assert!(!words.contains("4839"), "nothing to type it into: {words}");
                assert_fine(&[request], "no network");
            }
        }
    }
}

/// The longest text of Home and the notices, in each language beside a full list, and also on small
/// panels that hang upright or are square.
#[test]
fn what_helps_without_a_network_fits_in_every_language() {
    let door = Door {
        address: None,
        ..door()
    };
    let small = [SMALL, (SMALL.1, SMALL.0), (152, 152)];
    for size in SIZES.into_iter().chain(small) {
        for (lang, _) in LOCALES {
            let mut requests = Vec::new();
            for count in [1, 5, 12] {
                let mut request = home(&many(count), "colour", lang, size, Palette::Mono);
                request.data = home_data(&door, Some("A"));
                requests.extend(in_every_look(&request));
            }
            for kind in NOTICES {
                requests.extend(in_every_look(&notice(kind, &door, true, lang, size)));
            }
            assert_fine(&requests, "no network");
        }
    }
}

#[test]
fn every_notice_says_what_to_do() {
    let offline = Door {
        address: None,
        ..door()
    };
    let long = Door {
        address: Some("192.168.178.123:18080".to_owned()),
        name: NAMES[1].to_owned(),
        code: "48392071".to_owned(),
    };
    for (lang, sentences, look) in [
        (
            "en",
            [
                ["There is nothing to show yet", "choose what it shows"],
                ["The panel does not know the time", "takes the time from"],
                ["No data have arrived yet", "on a phone to see why"],
                ["The panel has no place yet", "where it hangs"],
                ["No calendar is connected yet", "connect one"],
                ["A calendar or a place is missing", "choose a place"],
                ["“Bus” cannot be drawn", "why"],
            ],
            ["router", "old name and password"],
        ),
        (
            "ru",
            [
                ["Показывать пока нечего", "выберите, что показывать"],
                ["Панель не знает, который час", "возьмёт время"],
                ["Данные ещё не пришли", "чтобы узнать почему"],
                ["У панели ещё нет места", "где она висит"],
                ["Календарь ещё не подключён", "подключите его"],
                ["Не хватает календаря или места", "выберите место"],
                ["«Bus» не получается нарисовать", "почему"],
            ],
            ["роутер", "старые имя и пароль"],
        ),
    ] {
        for (kind, [wrong, to_do]) in NOTICES.into_iter().zip(sentences) {
            for size in SIZES.into_iter().chain([SMALL]) {
                let online = notice(kind, &door(), true, lang, size);
                for request in in_every_look(&online) {
                    let words = words(&request);
                    for text in [wrong, to_do, "4839 2071"] {
                        assert!(words.contains(text), "{size:?} {text}: {words}");
                    }
                    assert_eq!(words.contains(ADDRESS), size != SMALL, "{words}");
                    assert_fine(&[request], wrong);
                }
                assert_fine(
                    &in_every_look(&notice(kind, &long, true, lang, size)),
                    wrong,
                );
                for request in in_every_look(&notice(kind, &offline, true, lang, size)) {
                    let words = words(&request);
                    for text in [wrong].iter().chain(&look) {
                        assert!(words.contains(text), "{size:?} {text}: {words}");
                    }
                    assert!(!words.contains(to_do) && !words.contains("4839"), "{words}");
                    assert_fine(&[request], "offline");
                }
            }
        }
    }
}

/// Nobody has chosen a language yet.
#[test]
fn the_first_notice_speaks_english_alone() {
    let offline = Door {
        address: None,
        ..door()
    };
    for (door, texts) in [
        (
            door(),
            ["Set up the panel", "Point the camera", "4839 2071"],
        ),
        (offline, ["Set up the panel", "not connected", "router"]),
    ] {
        for size in SIZES.into_iter().chain([SMALL]) {
            for request in in_every_look(&notice(Notice::Start, &door, false, "en", size)) {
                let words = words(&request);
                for text in texts {
                    assert!(words.contains(text), "{size:?} {text}: {words}");
                }
                assert!(words.is_ascii(), "{words}");
                assert_fine(&[request], "start");
            }
        }
    }
}

#[test]
fn small_panels_can_be_read() {
    let mut requests = everywhere(&many(12));
    requests.retain(|request| (request.surface.width, request.surface.height) == SMALL);
    for (kind, chosen) in NOTICES
        .map(|kind| (kind, true))
        .into_iter()
        .chain([(Notice::Start, false)])
    {
        for (lang, _) in LOCALES {
            requests.extend(in_every_look(&notice(kind, &door(), chosen, lang, SMALL)));
        }
    }
    for mut request in requests {
        request.line = vec![("A".to_owned(), "Next".to_owned())];
        assert_eq!(page_surface(&request), request.surface, "there is no line");
        assert_eq!(scan(&request), Some(3), "{}", request.plugin.id);
        let page = page(&request);
        let mut units = page.match_indices("rem");
        let is_unit =
            |(at, _): (usize, &str)| page[..at].ends_with(|sign: char| sign.is_ascii_digit());
        assert!(!units.any(is_unit), "a rem is smaller than a letter here");
        for size in page.split("font-size:").skip(1) {
            let (size, _) = size.split_once("px").unwrap();
            assert!(size.trim().parse::<f32>().unwrap() >= 11.0, "{size}");
        }
    }
    let line = vec![("A".to_owned(), "Next".to_owned())];
    let mut request = home(&many(3), "colour", "en", (400, 300), Palette::Mono);
    request.line = line;
    assert!(page_surface(&request).height < 300);
}

#[test]
fn the_code_can_be_scanned() {
    for size in SIZES {
        let mut requests = in_every_look(&home(&many(8), "colour", "en", size, Palette::Mono));
        for (kind, chosen) in [(Notice::Start, false), (Notice::Broken, true)] {
            requests.extend(in_every_look(&notice(kind, &door(), chosen, "ru", size)));
        }
        for request in requests {
            let module = scan(&request);
            let (id, theme) = (&request.plugin.id, &request.theme);
            assert!(
                module.is_some_and(|module| module >= 4),
                "{id} {theme} {size:?}: {module:?}"
            );
        }
    }
}

/// What the largest margins leave of every panel that can have some, lying and upright, with one or
/// both on two sides.
fn behind_mats() -> BTreeSet<(u32, u32)> {
    let mut sizes = BTreeSet::new();
    for description in known() {
        for turn in [Turn::None, Turn::Right] {
            let panel = description.panel(turn);
            let most = panel.most_margin;
            for (beside, above) in [(most, most), (most, 0), (0, most)] {
                let panel = panel.with_margins(&Margins {
                    top: above,
                    right: beside,
                    bottom: above,
                    left: beside,
                });
                if most > 0 {
                    sizes.insert((panel.width, panel.height));
                }
            }
        }
    }
    sizes
}

/// Nobody could sign in and take the margins back.
#[test]
fn no_mat_hides_the_code() {
    let sizes = behind_mats();
    assert!(sizes.len() > 20);
    for size in sizes {
        let requests = [
            home(&many(8), "colour", "en", size, Palette::Mono),
            notice(Notice::Start, &door(), false, "en", size),
        ];
        for request in requests.iter().flat_map(in_every_look) {
            let (id, theme) = (&request.plugin.id, &request.theme);
            let module = scan(&request);
            assert!(
                module.is_some_and(|module| module >= 2),
                "{id} {theme} {size:?}: {module:?}"
            );
        }
    }
}

#[test]
fn own_pages_fit_behind_the_largest_mat() {
    let area = |(width, height): &(u32, u32)| width * height;
    let sizes = behind_mats();
    let (wide, tall): (Vec<_>, Vec<_>) = sizes.into_iter().partition(|(w, h)| w > h);
    for sizes in [wide, tall] {
        let size = sizes.into_iter().min_by_key(area).unwrap();
        for (lang, _) in LOCALES {
            for parts in [parts(), many(12)] {
                let request = home(&parts, "colour", lang, size, Palette::Mono);
                assert_fine(&in_every_look(&request), "home");
            }
            for kind in NOTICES {
                let request = notice(kind, &door(), true, lang, size);
                assert_fine(&in_every_look(&request), "notice");
            }
        }
    }
}

/// What a mat leaves that covers 3 mm above, 12 on the right, 5 below and 10 on the left.
fn behind_a_usual_mat(id: &str, turn: Turn) -> (u32, u32) {
    let description = known().iter().find(|panel| panel.id == id).unwrap();
    let panel = description.panel(turn).with_margins(&Margins {
        top: 3,
        right: 12,
        bottom: 5,
        left: 10,
    });
    (panel.width, panel.height)
}

#[test]
fn upright_behind_a_mat_the_pages_stay_normal() {
    let usual = behind_a_usual_mat("waveshare-7.3-e", Turn::Right);
    assert_eq!(usual, (368, 758));
    // The others are behind the largest mat of 800x480, and the smallest normal page.
    for size in [usual, (320, 640), (320, 480)] {
        for (lang, _) in LOCALES {
            let mut requests = vec![
                home(&parts()[..3], "colour", lang, size, Palette::Mono),
                home(&many(12), "colour", lang, size, Palette::Mono),
            ];
            let time = "{{ '2026-12-29T09:45:00Z'|time }}";
            let times = [time, time, time].map(|time| part("Today", Some(time)));
            let mut twelve = home(&times, "colour", lang, size, Palette::Mono);
            twelve.locale.twelve_hours = true;
            requests.push(twelve);
            requests.extend(NOTICES.map(|kind| notice(kind, &door(), true, lang, size)));
            for request in requests.iter().flat_map(in_every_theme) {
                let words = words(&request);
                assert!(words.contains(ADDRESS), "{size:?}: {words}");
                let (id, theme) = (&request.plugin.id, &request.theme);
                assert!(scan(&request) >= Some(3), "{id} {theme} {lang} {size:?}");
                assert_fine(&[request], "behind a mat");
            }
        }
    }
    for size in [(300, 400), (240, 416), (272, 792), (360, 240), (390, 246)] {
        let small = home(&parts(), "colour", "en", size, Palette::Mono);
        assert!(!words(&small).contains(ADDRESS), "{size:?}");
    }
}

#[test]
fn lying_behind_a_mat_the_code_stays_large() {
    let size = behind_a_usual_mat("waveshare-5.65-f", Turn::None);
    for request in in_every_look(&home(&many(8), "colour", "en", size, Palette::Mono)) {
        assert!(scan(&request) >= Some(3), "{} {size:?}", request.theme);
        assert_fine(&[request], "behind a mat");
    }
}

/// The last one has a square page above the line of labels.
#[test]
fn own_pages_fit_upright_panels_of_every_shape() {
    let long = "Donaudampfschifffahrtsgesellschaftskapitän ".repeat(2)[..61].to_owned();
    let summary = format!("{long}\n{long}");
    for size in [
        (480, 800),
        (1200, 1600),
        (680, 960),
        (480, 648),
        (448, 600),
        (480, 510),
    ] {
        let mut requests = Vec::new();
        for lang in ["de", "fr", "pl", "ru"] {
            for count in 1..=9 {
                let with_long = vec![part(&long, Some(&summary)); count];
                for parts in [many(count), with_buttons(with_long, 4)] {
                    requests.push(home(&parts, "colour", lang, size, Palette::Mono));
                }
            }
        }
        for (lang, _) in LOCALES {
            requests.extend(NOTICES.map(|kind| notice(kind, &door(), true, lang, size)));
        }
        for mut request in requests.iter().flat_map(in_every_theme) {
            if request.locale.lang == "de" {
                let (id, theme) = (&request.plugin.id, &request.theme);
                assert!(scan(&request) >= Some(3), "{id} {theme} {size:?}");
            }
            // Or what has too little height would slide under the next part in silence. Only the part
            // of a notice with the code, the second one, may give way.
            let parts = if request.plugin.id == "notice" { 1 } else { 2 };
            let template = &request.plugin.template;
            request.plugin.template = template.replacen("min-height: 0", "min-height: auto", parts);
            assert_fine(&[request], "upright");
        }
    }
}

#[test]
fn a_summary_says_the_main_fact_first() {
    let weather = open("weather").unwrap();
    let sample = read_sample("berlin", &weather.samples[0].1).unwrap();
    for (lang, rest) in [
        ("en", "Rain from 12:00 to 20:00"),
        ("ru", "Дождь с 12:00 до 20:00"),
    ] {
        let mut part = part("Weather", weather.summary.as_deref());
        part.texts = weather.text(lang, "colour").texts;
        part.data = sample.data.clone();
        let mut request = home(&[part], "colour", lang, SIZES[0], Palette::Mono);
        request.now = sample.now;
        request.plugin.template =
            "{% for tile in tiles %}{{ tile.fact }}|{{ tile.rest }}|{{ tile.title }}{% endfor %}"
                .to_owned();
        assert_eq!(page(&request), format!("6°|{rest}|Weather"));

        request.parts[0].data.clear(); // nothing has arrived yet
        let filled = fill(&request, &Value::Null).unwrap();
        assert_eq!(filled.html, "||Weather");
        assert_eq!(filled.problems, [""; 0]);
    }
}

#[test]
fn a_summary_knows_its_screen() {
    let summary = "\n {{ settings.unit }} {{ state.n }} \n\n{{ t('left') }} <b>\nthird";
    let mut part = part("Tasks", Some(summary));
    part.settings = json!({ "unit": "km" }).as_object().unwrap().clone();
    part.state = json!({ "n": 5 }).as_object().unwrap().clone();
    part.texts = vec![("en".to_owned(), r#"{"left": "left"}"#.to_owned())];
    let mut request = home(&[part], "colour", "en", SIZES[0], Palette::Mono);
    request.plugin.template =
        "{% for tile in tiles %}{{ tile.fact }}|{{ tile.rest }}{% endfor %}".to_owned();
    assert_eq!(page(&request), "km 5|left &lt;b&gt;");
}

#[test]
fn a_broken_summary_costs_its_lines() {
    let work = "{% for a in range(9999) %}{% for b in range(9999) %}{% endfor %}{% endfor %}";
    let memory = "{% set all = namespace(x=[]) %}{% for i in range(999) %}\
                  {% set all.x = [all.x, 'x' * 1000000 ~ i] %}{% endfor %}";
    for (summary, problem) in [
        ("{{ 1|shine }}", "line 1: unknown filter"),
        (work, "the template does too much work"),
        (memory, "the template does too much work"),
    ] {
        let parts = vec![part("Good", Some("7°\nRain")), part("Bad", Some(summary))];
        let mut request = home(&parts, "colour", "en", SIZES[0], Palette::Mono);
        let words = words(&request);
        for text in ["Good", "7°", "Rain", "Bad"] {
            assert!(words.contains(text), "{words}");
        }
        let (reply, picture) = run_job(Path::new(PROGRAM), &request).unwrap();
        assert_eq!(reply.problems.len(), 1, "{:?}", reply.problems);
        let expected = format!("Bad, summary.txt: {problem}");
        assert!(
            reply.problems[0].starts_with(&expected),
            "{:?}",
            reply.problems
        );
        request.parts[1].summary = None;
        let (_, without) = run_job(Path::new(PROGRAM), &request).unwrap();
        assert!(picture == without, "{problem}");
    }
}

#[test]
fn check_finds_a_broken_summary() {
    let mut weather = open("weather").unwrap();
    weather.samples.truncate(1);
    let manifest = Arc::make_mut(&mut weather.manifest);
    manifest.views.clear();
    manifest.actions.clear();
    weather.template = "<p>Weather</p>".to_owned();
    weather.layouts.clear();
    weather.summary = Some("{{ t('lost') }}".to_owned());
    let verdict = check(Path::new(PROGRAM), &weather, true);
    let texts: Vec<_> = verdict.problems.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["Weather, summary.txt: missing text: lost"]);
    let place = verdict.problems[0].picture.as_deref().unwrap();
    assert!(place.starts_with("Home, "), "{place}");
}

#[test]
fn home_and_notices_pass_the_check() {
    for plugin in own() {
        let verdict = check(Path::new(PROGRAM), &plugin, true);
        assert_eq!(verdict.problems, [], "{}", verdict.plugin);
        let sizes = SIZES.len() + 1;
        let pictures = plugin.samples.len() * THEMES.len() * sizes * 2 * LOCALES.len();
        assert_eq!(verdict.pictures, pictures, "the small panel too");
    }
}

/// The samples hold what the program would give.
#[test]
fn samples_have_the_form_of_the_real_data() {
    let data = |id: &str, name: &str| {
        let samples = plugin(id).samples;
        let (name, json) = samples.iter().find(|(its, _)| its == name).unwrap();
        read_sample(name, json).unwrap().data
    };
    let door = door();
    assert_eq!(data("home", "day"), home_data(&door, Some("A")));
    let start = notice_data(Notice::Start, &door, None, true);
    assert_eq!(data("notice", "start"), start);
    let broken = notice_data(Notice::Broken, &door, Some("Bus"), false);
    assert_eq!(data("notice", "broken"), broken);
}

#[test]
fn home_and_notices_cannot_be_put_into_the_list() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("home-copied");
    let _ = std::fs::remove_dir_all(&folder); // an error means that there was none
    for id in ["home", "notice"] {
        assert_eq!(open(id).unwrap().manifest.id, id);
        assert!(open_beside(Path::new(""), id).is_err());
        let copied = folder.join(id);
        std::fs::create_dir_all(&copied).unwrap();
        let manifest = format!("id = \"{id}\"\napi = 0\nname = \"Mine\"\nupdate = \"1h\"\n");
        std::fs::write(copied.join("plugin.toml"), manifest).unwrap();
        std::fs::write(copied.join("template.html"), "<p>Mine</p>").unwrap();
    }
    let (plugins, refused) = all(&folder, "en");
    assert!(!plugins.contains_key("home") && !plugins.contains_key("notice"));
    assert_eq!(refused.len(), 2);
    for reason in refused {
        assert!(
            reason
                .cause
                .text
                .ends_with("is the name of a built-in plugin"),
            "{reason:?}"
        );
    }
}
