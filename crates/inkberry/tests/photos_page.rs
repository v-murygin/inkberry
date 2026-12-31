//! The photos of a plugin: the wall on its page, the page of each, and what adding needs.

#[path = "common/site.rs"]
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::plugins::open_beside;
use inkberry_core::change::Refusal;
use inkberry_core::data::Fit;
use inkberry_core::image::Palette;
use inkberry_core::input::Entry;
use inkberry_core::settings::Screen;
use jiff::Timestamp;
use serde_json::{Value, json};

use common::{Answer, Call, World, langs, setup};

const FOLDER: &str = "/photos/photos";
const PAGE: &str = "/plugins/photos";

/// The board has the program's own Photos beside the usual plugins, with a folder for this test.
fn world(test: &str) -> World {
    let world = World::new(setup());
    world.is_real.store(true, Ordering::SeqCst);
    let plugin = open_beside(Path::new(""), "photos").unwrap();
    let mut state = world.state.lock().unwrap();
    let manifest = plugin.manifest.clone();
    state.setup.plugins.insert("photos".to_owned(), manifest);
    Arc::make_mut(&mut state.plugins).insert("photos".to_owned(), Arc::new(plugin));
    state.setup.settings.screens.push(Screen {
        id: "photos".to_owned(),
        plugin: "photos".to_owned(),
        ..Screen::default()
    });
    state.data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("photos-page-{test}"));
    let _ = fs::remove_dir_all(&state.data);
    drop(state);
    world
}

/// Puts a photo of this size on the card: the pages read no more than the head of its file. `at` is
/// when it was added; without that the board had no time.
fn put(world: &World, at: Option<&str>, (width, height): (u32, u32)) -> String {
    let mut state = world.state.lock().unwrap();
    let folder = state.data.join("photos/photos");
    let names = state.photos.entry("photos".to_owned()).or_default();
    let number = at.map(|at| at.parse::<Timestamp>().unwrap().as_second());
    let name = format!("{:06}.png", number.unwrap_or(names.len() as i64 + 1));
    let mut head = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(&name), head).unwrap();
    names.push(name.clone());
    names.sort();
    name
}

fn slashes(answer: &Answer) -> String {
    answer.text().replace("&#x2f;", "/")
}

fn page(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    slashes(&answer)
}

/// The words of a page, without its tags.
fn words(html: &str) -> String {
    let html = html.split("<script type=").next().unwrap();
    let parts = html.split('<').map(|part| part.split_once('>'));
    let words: Vec<_> = parts.flatten().map(|(_, words)| words).collect();
    words.join("").replace("&#x27;", "'")
}

fn data(html: &str) -> Value {
    let (_, rest) = html.split_once("id=\"data\">").unwrap();
    serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap()
}

/// The values of `name` in all tags.
fn values(html: &str, name: &str) -> Vec<String> {
    let mark = format!(" {name}=\"");
    let marks = html.split(&mark).skip(1);
    let values = marks.map(|rest| rest.split('"').next().unwrap());
    values.map(str::to_owned).collect()
}

/// The links and the pictures of the wall.
fn wall(html: &str) -> Vec<(String, String)> {
    let (_, rest) = html.split_once("<ul class=\"wallof\"").unwrap();
    let wall = rest.split_once("</ul>").unwrap().0;
    let (links, pictures) = (values(wall, "href"), values(wall, "src"));
    assert_eq!(links.len(), pictures.len());
    links.into_iter().zip(pictures).collect()
}

fn speak(world: &World, lang: &str) {
    world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
}

#[test]
fn the_wall_shows_what_is_there() {
    let world = world("wall");
    let html = page(&world, PAGE);
    assert!(html.contains("None yet. Without photos this plugin does not appear on the panel."));
    assert!(wall(&html).is_empty());
    assert!(html.contains("type=\"file\"") && html.contains("Add photos"));
    // A sample hangs there, and nothing can be shown.
    assert!(html.contains("src=\"/preview?change=screen&amp;id=photos&amp;"));
    assert!(html.contains("&amp;settings.profile=pale\""));
    assert!(!words(&html).contains("Show it for"));
    assert!(html.contains("<noscript><p class=\"small quiet\">Adding photos needs JavaScript"));

    let old = put(&world, None, (800, 480));
    let html = page(&world, PAGE);
    assert_eq!(wall(&html).len(), 1);
    assert!(words(&html).contains("1 photo. "));
    assert!(words(&html).contains("Show it for 10 minutes"));
    assert!(html.contains("src=\"/tiles/photos\""));
    assert!(
        !html.contains("Move the photo"),
        "nobody knows which one hangs"
    );

    let new = put(&world, Some("2026-12-27T12:00:00Z"), (800, 480));
    let html = page(&world, PAGE);
    let links: Vec<_> = wall(&html).into_iter().map(|(link, _)| link).collect();
    let address = |name: &str| format!("{PAGE}/photos/{name}");
    assert_eq!(links, [address(&new), address(&old)], "the newest first");
    assert!(html.contains("alt=\"Photo 1, added on 27 December\""));
    assert!(html.contains("alt=\"Photo 2\""));
    assert_eq!(html.matches("loading=\"lazy\"").count(), 2);
    assert!(words(&html).contains("Button B on the frame shows the next photo at any time."));

    // What hangs now is in the frame and can be moved.
    let due = ("photos".to_owned(), old.clone());
    world.state.lock().unwrap().due.extend([due]);
    let html = page(&world, PAGE);
    let link = format!("href=\"{}\">Move the photo<", address(&old));
    assert!(html.contains(&link) && html.contains("class=\"frame\""));
    let all = words(&html);
    let place = |words: &str| all.find(words).unwrap();
    assert!(place("Show it for 10 minutes") < place("Add photos"));
    let (_, below) = all.split_once("Add photos").unwrap();
    assert!(below.contains("Settings"));

    for _ in 2..50 {
        put(&world, None, (800, 480));
    }
    let html = page(&world, PAGE);
    assert_eq!(wall(&html).len(), 50);
    assert!(!html.contains("type=\"file\""));
    assert!(words(&html).contains("There is room for 50 photos. Delete some to add others."));
}

/// Chinese has no space between sentences.
#[test]
fn the_number_of_photos_stands_before_the_hours() {
    let world = world("number");
    put(&world, None, (800, 480));
    for (lang, both) in [("en", "1 photo. "), ("zh-Hans", "1张照片。不")] {
        speak(&world, lang);
        let page = words(&page(&world, PAGE));
        assert!(page.contains(both), "{lang}: {page}");
    }
}

#[test]
fn photos_can_come_with_their_plugin() {
    let world = world("new");
    let html = page(&world, "/plugins/add/photos");
    assert!(
        words(&html).contains("The photo on the nail is a sample. Choose your own, now or later.")
    );
    assert!(html.contains("Choose photos") && html.contains("type=\"file\""));
    // The form goes first, so the photos are no field of it.
    let (_, file) = html.split_once("id=\"file\"").unwrap();
    assert!(!file.split('>').next().unwrap().contains(" name="));
    assert!(html.contains("src=\"/preview?change=screen&amp;plugin=photos&amp;"));
    assert!(html.contains("/js/photos.js"));

    let html = page(&world, "/plugins/photos/added");
    assert!(html.contains("src=\"/preview?"), "none yet");
    put(&world, None, (800, 480));
    let html = page(&world, "/plugins/photos/added");
    assert!(html.contains("src=\"/tiles/photos\""));
    assert!(!page(&world, "/plugins/weather").contains("photos.js"));
}

#[test]
fn each_profile_has_its_picture() {
    let world = world("profiles");
    let choose = |key: &str, value: &str| {
        let mut state = world.state.lock().unwrap();
        let its = state.setup.settings.screens.last_mut().unwrap();
        its.settings.insert(key.to_owned(), value.into());
    };
    let choice = || {
        let html = page(&world, PAGE);
        let (_, rest) = html.split_once("<div class=\"looks pair\">").unwrap();
        rest.split_once("</fieldset>").unwrap().0.to_owned()
    };
    // The first settings files had this key. It counts no more and is no problem.
    choose("colors", "vivid");
    let html = choice();
    let expected = [
        ("smooth", "Bright, smooth"),
        ("grainy", "Bright, grainy"),
        ("pale", "Light, pale"),
        ("natural", "Dark, natural"),
    ];
    let named = expected.map(|(profile, _)| profile);
    assert_eq!(values(&html, "value"), named);
    let pictures = values(&html, "src");
    for (picture, (profile, name)) in pictures.iter().zip(expected) {
        assert!(picture.starts_with("/preview?change=screen&amp;id=photos&amp;"));
        let chosen = format!("settings.profile={profile}");
        assert!(
            picture.split("&amp;").any(|part| part == chosen),
            "{picture}"
        );
        assert!(html.contains(name));
    }
    assert_eq!(pictures.len(), 4);
    assert!(tag(&html, "value=\"smooth\"").ends_with(" checked"));

    choose("profile", "pale");
    assert!(tag(&choice(), "value=\"pale\"").ends_with(" checked"));
    let seen = values(tag(&page(&world, PAGE), "name=\"seen\""), "value").remove(0);
    let form = "change=screen&id=photos&plugin=photos&settings.profile=grainy&seen=";
    let answer = world.post("/change", &format!("{form}{seen}"));
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(tag(&choice(), "value=\"grainy\"").ends_with(" checked"));

    world.state.lock().unwrap().setup.panel.palette = Palette::Mono;
    let html = page(&world, PAGE);
    assert!(!html.contains("How photos look") && html.contains("How often they change"));
}

#[test]
fn an_address_changes_with_its_picture() {
    let world = world("address");
    let name = put(&world, None, (600, 600));
    let version = || {
        let picture = wall(&page(&world, PAGE)).swap_remove(0).1;
        let (address, version) = picture.split_once("?v=").unwrap();
        assert_eq!(address, format!("{FOLDER}/{name}"));
        version.to_owned()
    };
    let mut last = version();
    let mut changed = |what: &str| {
        let now = version();
        let is_other = now != last;
        last = now;
        assert!(is_other, "{what}");
    };
    let settings = |change: &dyn Fn(&mut Screen)| {
        let mut state = world.state.lock().unwrap();
        change(state.setup.settings.screens.last_mut().unwrap());
    };
    settings(&|its| {
        its.settings.insert("profile".to_owned(), "pale".into());
    });
    changed("the profile");
    let fits = json!({ name.clone(): "fill" }).as_object().unwrap().clone();
    let fits = [("fits".to_owned(), Value::from(fits))]
        .into_iter()
        .collect();
    let mut state = world.state.lock().unwrap();
    state.states.insert("photos".to_owned(), fits);
    drop(state);
    changed("how it fits");
    let mut state = world.state.lock().unwrap();
    let panel = &mut state.setup.panel;
    (panel.width, panel.height) = (panel.height, panel.width);
    drop(state);
    changed("the panel is turned");
    settings(&|its| its.name = Some("Holidays".to_owned()));
    assert_eq!(version(), last);
}

#[test]
fn each_photo_has_its_page() {
    let world = world("page");
    let one = put(&world, None, (800, 480));
    let two = put(&world, Some("2025-10-18T12:00:00Z"), (800, 480));
    let three = put(&world, Some("2026-12-24T23:30:00Z"), (800, 480));
    let address = |name: &str| format!("{PAGE}/photos/{name}");
    for (name, title, lead, [before, after]) in [
        (&three, "Photo 1 of 3", "Added on 25 December", [&one, &two]),
        (
            &two,
            "Photo 2 of 3",
            "Added on 18 October 2025",
            [&three, &one],
        ),
        (&one, "Photo 3 of 3", "", [&two, &three]),
    ] {
        let html = page(&world, &address(name));
        assert!(html.contains(&format!("<h1>{title}</h1>")), "{name}");
        assert_eq!(words(&html).contains("Added on"), !lead.is_empty());
        assert!(words(&html).contains(lead));
        for (other, word) in [(before, "Previous photo"), (after, "Next photo")] {
            let link = format!("href=\"{}\" aria-label=\"{word}\">", address(other));
            assert!(html.contains(&link), "{html}");
        }
        assert!(html.contains(&format!("src=\"{FOLDER}/{name}?v=")));
        assert!(html.contains(&format!("<a href=\"{PAGE}\">Photos</a>")));
    }
    speak(&world, "ru");
    let html = page(&world, &address(&three));
    assert!(html.contains("<h1>Снимок 1 из 3</h1>"));
    assert!(words(&html).contains("Добавлен 25 декабря"));
    // The year has a full stop of its own there.
    let html = page(&world, &address(&two)).replace('\u{202f}', " ");
    assert!(html.contains("<p>Добавлен 18 октября 2025 г.</p>"));
    speak(&world, "en");

    for gone in ["000009.png", "x"] {
        let answer = world.get(&address(gone));
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{gone}");
        assert!(slashes(&answer).contains("<a class=\"do main\" href=\"/"));
    }
    assert_eq!(
        world.get("/plugins/weather/photos/000001.png").status,
        StatusCode::NOT_FOUND
    );

    // The only one leads nowhere.
    world
        .state
        .lock()
        .unwrap()
        .photos
        .insert("photos".to_owned(), vec![one.clone()]);
    assert!(!page(&world, &address(&one)).contains("Previous photo"));
}

/// The choice that is on.
fn chosen(html: &str) -> String {
    let tags = html
        .split("<input")
        .map(|tag| tag.split('>').next().unwrap());
    let mut on = tags.filter(|tag| tag.contains("name=\"fit\"") && tag.contains(" checked"));
    let on = on.next().unwrap();
    values(on, "value").swap_remove(0)
}

/// The sentence of a choice.
fn says(html: &str, way: &str) -> String {
    let (_, rest) = html.split_once(&format!("id=\"says-{way}\"")).unwrap();
    let words = rest.split_once('>').unwrap().1;
    words.split('<').next().unwrap().to_owned()
}

/// The tag that has this text, with both ends.
fn tag<'a>(html: &'a str, has: &str) -> &'a str {
    let place = html.find(has).unwrap_or_else(|| panic!("no {has}"));
    let start = html[..place].rfind('<').unwrap();
    &html[start..place + html[place..].find('>').unwrap()]
}

#[test]
fn a_photo_is_fitted() {
    let world = world("fit");
    let square = put(&world, None, (600, 600));
    let address = format!("{FOLDER}/{square}");
    let html = page(&world, &format!("{PAGE}/photos/{square}"));
    assert_eq!(chosen(&html), "auto");
    let lost = "It is shown whole: filling the panel would cut off 40%.";
    assert_eq!(says(&html, "auto"), lost);
    let seen = "The whole photo can be seen, with white at the sides.";
    assert_eq!(says(&html, "whole"), seen);
    let cut = "It fills the panel. 40% is cut off at the top and bottom.";
    assert_eq!(says(&html, "fill"), cut);
    // A browser that goes back would show a choice that was not saved, without the line to save it.
    assert!(tag(&html, "id=\"edit\"").contains(" autocomplete=\"off\""));
    // What place.js needs.
    for data in [
        "data-w=\"600\" data-h=\"600\" data-wide=\"800\" data-high=\"480\"".to_owned(),
        format!("data-plain=\"{address}/plain\""),
        format!("action=\"{address}\""),
    ] {
        assert!(html.contains(&data), "{data}");
    }
    // Without script nobody can place it, but the others work, and there is a picture of each.
    let hand = html
        .split("<label")
        .find(|its| its.contains("value=\"hand\""));
    assert!(hand.unwrap().starts_with(" class=\"scripted\""));
    assert!(tag(&html, "id=\"bar\"").contains(" disabled"));
    let picture = tag(&html, "formmethod=\"get\"");
    assert!(picture.contains(&format!("formaction=\"{address}\"")));
    for field in ["x", "y", "size"] {
        assert!(tag(&html, &format!("name=\"{field}\"")).contains(" disabled"));
    }

    // The browser sends the round button; the answer leads back to this page.
    let answer = world.post(&address, "fit=fill");
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    let entry = |photo: &str, fit| {
        let photo = photo.to_owned();
        Call::Enter("photos".to_owned(), Entry::Fit { photo, fit })
    };
    assert_eq!(world.calls(), [entry(&square, Some(Fit::Fill))]);
    let html = page(&world, answer.header(LOCATION));
    assert_eq!(chosen(&html), "fill");
    assert!(html.contains("data-said"));

    let place = Fit::Hand {
        x: 0.45,
        y: 0.36,
        size: 1.3,
    };
    let answer = world.post(&address, "fit=hand&x=0.45&y=0.36&size=1.3");
    assert_eq!(world.calls(), [entry(&square, Some(place))]);
    let html = page(&world, answer.header(LOCATION));
    assert_eq!(chosen(&html), "hand");
    assert!(!html.contains("<label class=\"scripted\""));
    for (field, value) in [("x", "0.45"), ("y", "0.36"), ("size", "1.3")] {
        let field = tag(&html, &format!("name=\"{field}\""));
        assert!(field.contains(&format!("value=\"{value}\"")), "{field}");
        assert!(!field.contains("disabled"));
    }
    world.post(&address, "fit=auto&x=0.45&y=0.36&size=1.3");
    assert_eq!(world.calls(), [entry(&square, None)]);
    let html = page(&world, &format!("{PAGE}/photos/{square}"));
    assert_eq!(chosen(&html), "auto");

    let wide = put(&world, None, (2000, 600));
    let html = page(&world, &format!("{PAGE}/photos/{wide}"));
    let seen = "The whole photo can be seen, with white above and below.";
    assert_eq!(says(&html, "whole"), seen);
    let cut = "It fills the panel. 50% is cut off at the sides.";
    assert_eq!(says(&html, "fill"), cut);
    let little = put(&world, None, (1600, 1200));
    let html = page(&world, &format!("{PAGE}/photos/{little}"));
    let cut = "It fills the panel. 20% is cut off at the top and bottom.";
    assert_eq!(says(&html, "auto"), cut);

    // It has the shape of the panel, but can come closer.
    let same = put(&world, None, (1600, 961));
    let html = page(&world, &format!("{PAGE}/photos/{same}"));
    for way in ["auto", "whole", "fill"] {
        let same = "The photo has the shape of the panel and fills it.";
        assert_eq!(says(&html, way), same);
    }
    assert!(html.contains("value=\"hand\""));

    speak(&world, "ru");
    let html = page(&world, &format!("{PAGE}/photos/{square}"));
    let lost = "Будет виден весь: во всю панель срезалось бы 40\u{a0}% снимка.";
    assert_eq!(says(&html, "auto"), lost);
    speak(&world, "en");

    // What was chosen stays when it could not be saved.
    *world.entered.lock().unwrap() = Err(Refusal::NotSaved("full".to_owned()));
    let answer = world.post(&format!("{FOLDER}/{wide}"), "fit=hand&x=0.2&y=0.5&size=1");
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    let html = slashes(&answer);
    assert_eq!(chosen(&html), "hand");
    assert!(tag(&html, "name=\"x\"").contains("value=\"0.2\""));
    assert!(tag(&html, "id=\"edit\"").contains(" data-open"));
    assert!(html.contains("Save again") && html.contains("Photo 3 of 4"));
}

#[test]
fn a_panel_that_hangs_upright_has_its_own_window() {
    let world = world("upright");
    let name = put(&world, None, (600, 600));
    let mut state = world.state.lock().unwrap();
    let panel = &mut state.setup.panel;
    (panel.width, panel.height) = (480, 800);
    drop(state);
    let html = page(&world, &format!("{PAGE}/photos/{name}"));
    assert!(html.contains("class=\"bench tall\""));
    assert!(html.contains("data-wide=\"480\" data-high=\"800\""));
}

#[test]
fn a_photo_is_deleted() {
    let world = world("delete");
    let one = put(&world, None, (800, 480));
    let address = format!("{FOLDER}/{one}");
    let html = page(&world, &format!("{PAGE}/photos/{one}"));
    let text = words(&html);
    assert!(text.contains("Delete this photo?"));
    assert!(
        text.contains("It is erased from the memory card of the panel. It stays on your phone.")
    );
    let (_, question) = html.split_once("popover role").unwrap();
    assert!(question.contains(&format!("action=\"{address}\"")));
    assert!(question.contains("name=\"delete\""));

    // Deleting the plugin says what goes with it.
    let text = words(&page(&world, PAGE));
    assert!(
        text.contains(
            "1 photo is erased from the memory card of the panel. It stays on your phone."
        )
    );
    assert!(text.contains("Its look, settings and hours are deleted."));

    for _ in 0..2 {
        let answer = world.post(&address, "delete=on");
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        let html = page(&world, answer.header(LOCATION));
        assert!(words(&html).contains("The photo is deleted."));
        assert!(wall(&html).is_empty());
    }
    // Somebody else was faster.
    let answer = world.post(&address, "fit=fill");
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let html = slashes(&answer);
    assert!(
        words(&html).contains("Someone else has deleted this photo"),
        "{html}"
    );
    assert!(html.contains(&format!("<a class=\"do main\" href=\"{PAGE}\">")));
}

#[test]
fn every_refusal_has_a_sentence() {
    let world = world("refusals");
    let script = world.get("/js/photos.js").text();
    // Those that `web/uploads.rs` answers with; the script waits after `busy`.
    let keys = [
        "too_large",
        "not_a_picture",
        "damaged",
        "too_many",
        "gone",
        "card_full",
        "failed",
    ];
    assert!(script.contains("busy"));
    let mut texts = BTreeSet::new();
    let langs = langs();
    for lang in &langs {
        speak(&world, lang);
        for address in [PAGE, "/plugins/add/photos"] {
            let data = data(&page(&world, address));
            let wrong = &data["photos"]["wrong"];
            for key in keys.into_iter().chain(["silent"]) {
                let text = wrong[key].as_str().unwrap_or_default();
                let says_more = text.contains(". ") || text.trim_end_matches('。').contains('。');
                assert!(says_more, "says what to do: {lang} {key} {text}");
                texts.insert(text.to_owned());
            }
        }
    }
    assert_eq!(texts.len(), 8 * langs.len(), "each language has its own");
    // Those that are about one photo name it.
    speak(&world, "en");
    let data = data(&page(&world, PAGE));
    for key in ["too_large", "not_a_picture", "damaged"] {
        assert!(
            data["photos"]["wrong"][key]
                .as_str()
                .unwrap()
                .contains("{{name}}"),
            "{key}"
        );
    }
}

#[test]
fn the_script_keeps_the_rules() {
    let world = world("script");
    put(&world, None, (600, 600));
    for (address, script) in [
        (PAGE, "type=\"module\" src=\"/js/photos.js\""),
        (
            "/plugins/add/photos",
            "type=\"module\" src=\"/js/photos.js\"",
        ),
        ("/plugins/photos/photos/000001.png", "src=\"/js/place.js\""),
    ] {
        let html = page(&world, address);
        assert!(
            !html.contains(" style=") && !html.contains("<style"),
            "{address}"
        );
        assert!(
            !html.contains(" onclick=") && !html.contains("<script>"),
            "{address}"
        );
        assert!(html.contains(&format!("<script {script}>")), "{address}");
    }
    let script = world.get("/js/photos.js").text();
    assert!(script.contains("import { shrinkPhoto } from \"/photo.js\""));
    assert!(!script.contains("Promise.all"), "one at a time");
}

#[test]
fn the_pages_stay_light() {
    let world = world("light");
    for _ in 0..12 {
        put(&world, None, (600, 600));
    }
    for address in [
        PAGE,
        "/plugins/add/photos",
        "/plugins/photos/photos/000001.png",
    ] {
        let html = page(&world, address);
        let head = html.split("<noscript><link").next().unwrap();
        let rest = html.split("</head>").nth(1).unwrap();
        let mut links = values(head, "href");
        links.extend(values(head, "src"));
        links.extend(values(rest, "src"));
        links.retain(|link| link.ends_with(".css") || link.ends_with(".js"));
        links.push("/photo.js".to_owned());
        let weight: usize = links.iter().map(|link| world.get(link).body.len()).sum();
        assert!(
            weight > 10_000 && weight <= 46_080,
            "{address}: {weight} {links:?}"
        );
    }
}
