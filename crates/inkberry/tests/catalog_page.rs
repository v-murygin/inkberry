//! The list of plugins by other people: its ends on the page "Plugins" and the page of all of it.

#[path = "common/site.rs"]
mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use inkberry::others::{Entry, Look, News};
use inkberry::web::pages::others::find;
use inkberry_core::manifest::{Category, Manifest};
use inkberry_core::rights::{Asks, Key, Rights};

use common::{
    Call, RATES, RATES_PLACE, RATES_TEXTS, World, between, from_link, have, listed, page, plugin,
    setup, words,
};

/// A board that knows this many entries.
fn with(count: usize) -> World {
    let world = World::new(setup());
    news(&world, |news| news.list.entries = listed(count));
    world
}

fn news(world: &World, change: impl FnOnce(&mut News)) {
    let mut state = world.state.lock().unwrap();
    change(Arc::make_mut(&mut state.news));
}

fn get(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    page(&answer).replace("&amp;", "&")
}

/// The names in the list of a page.
fn names(html: &str) -> Vec<String> {
    let html = html
        .split_once("id=\"others\"")
        .map_or(html, |(_, rest)| rest);
    let html = html.split("id=\"give\"").next().unwrap();
    let names = html.split("<h3>").skip(1);
    names
        .map(|rest| rest.split('<').next().unwrap().to_owned())
        .collect()
}

#[test]
fn the_way_to_the_end_works_without_script() {
    let html = get(&with(1), "/plugins");
    let head = between(&html, "<h1>Plugins</h1>", "<section");
    for (id, word) in [
        ("others", "Find more plugins"),
        ("give", "From a link or a file"),
    ] {
        assert!(
            head.contains(&format!("<a class=\"do\" href=\"#{id}\">{word}</a>")),
            "{head}"
        );
        // It gets the focus.
        assert_eq!(
            html.matches(&format!("id=\"{id}\" tabindex=\"-1\""))
                .count(),
            1,
            "{id}"
        );
    }
    let html = get(&with(0), "/plugins");
    let head = between(&html, "<h1>Plugins</h1>", "<section");
    assert!(!head.contains("#others") && head.contains("#give"));
    assert!(!html.contains("id=\"others\""));
}

#[test]
fn six_entries_and_the_way_to_all() {
    for (count, shown, all) in [
        (1, 1, None),
        (6, 6, None),
        (7, 6, Some("Show all 7 plugins")),
        (250, 6, Some("Show all 250 plugins")),
    ] {
        let html = get(&with(count), "/plugins");
        assert_eq!(names(&html).len(), shown, "{count}");
        assert_eq!(html.contains("href=\"/catalog\""), all.is_some(), "{count}");
        assert!(
            all.is_none_or(|all| html.contains(&format!(">{all}</a>"))),
            "{html}"
        );
    }
    // Installed ones make room for others. With nothing left to install, the way to all stays.
    let world = with(8);
    let install = |number: usize| {
        let manifest = RATES.replace("\"rates\"", &format!("\"plugin-{number}\""));
        have(
            &world,
            plugin(&manifest, RATES_TEXTS),
            Some(from_link(RATES_PLACE, "1a")),
        );
    };
    install(1);
    install(3);
    let html = get(&world, "/plugins");
    assert_eq!(
        names(&html),
        [2, 4, 5, 6, 7, 8].map(|number| format!("Plugin {number}"))
    );
    assert!(html.contains("Show all 8 plugins"));
    (1..=8).for_each(install);
    let html = get(&world, "/plugins");
    assert!(names(&html).is_empty() && html.contains("Show all 8 plugins"));
}

#[test]
fn the_chosen_ones_stand_first() {
    let world = with(9);
    let first = ["plugin-7", "plugin-2", "gone", "plugin-9"];
    news(&world, |news| {
        news.list.first = first.map(str::to_owned).to_vec();
    });
    let shown = || names(&get(&world, "/plugins"));
    let plugins = |numbers: [u8; 6]| numbers.map(|number| format!("Plugin {number}"));
    // The others fill up as ever: one of each category.
    assert_eq!(shown(), plugins([7, 2, 9, 1, 3, 5]));
    let manifest = RATES.replace("\"rates\"", "\"plugin-2\"");
    let source = Some(from_link(RATES_PLACE, "1a"));
    have(&world, plugin(&manifest, RATES_TEXTS), source);
    assert_eq!(shown(), plugins([7, 9, 1, 3, 4, 5]));
}

#[test]
fn an_entry_has_what_one_needs_to_choose() {
    let world = with(2);
    let html = get(&world, "/plugins");
    let card = html.split("<li><div class=\"pic\">").last().unwrap();
    for part in [
        "<h3>Plugin 2</h3>",
        "by Ana Ferreira",
        "What number 2 shows.",
        "/catalog/plugin-2.png",
        "method=\"post\" action=\"/install/listed\"",
        "name=\"id\" value=\"plugin-2\" aria-label=\"Install: Plugin 2\">Install<",
    ] {
        assert!(card.contains(part), "{part} in {card}");
    }
    world.calls();
    let picture = world.get("/catalog/plugin-2.png");
    assert!(picture.body.starts_with(b"\x89PNG"));
    assert!(picture.header(CACHE_CONTROL).contains("max-age"));
    assert_eq!(
        world.calls(),
        [Call::ListPicture("plugin-2.png".to_owned())]
    );
    for name in ["plugin-3.png", "..%2Flist.toml", "plugin-2"] {
        let status = world.get(&format!("/catalog/{name}")).status;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
    }
    assert_eq!(world.calls(), []);
}

/// It takes no room on the card, but can be read before the press that installs.
#[test]
fn what_a_plugin_may_do_opens_at_a_press() {
    let world = with(2);
    for address in ["/catalog", "/plugins"] {
        let html = get(&world, address);
        for number in [1, 2] {
            let id = format!("may-plugin-{number}");
            let button =
                format!("popovertarget=\"{id}\" aria-label=\"What it may do: Plugin {number}\"");
            assert_eq!(html.matches(&button).count(), 1, "{address}: {button}");
            let opened = between(&html, &format!("id=\"{id}\" popover>"), "</div>");
            assert!(opened.contains("<ul class=\"can\">"), "{address}: {opened}");
        }
        let lists = html.matches("<ul class=\"can\"").count();
        assert_eq!(lists, 2, "{address}: nowhere else");
    }
}

/// What matters for the choice, as titles. That a plugin has a program, and what this may send on,
/// stands on its own page.
#[test]
fn a_card_says_what_the_plugin_may_do() {
    let world = with(1);
    let card = |manifest: &str| {
        let manifest = Manifest::parse(manifest).unwrap();
        news(&world, |news| {
            news.list.entries[0].may = Rights::of(&manifest);
            news.list.entries[0].key = Key::of(&manifest);
        });
        let html = get(&world, "/catalog");
        let list = between(&html, "<ul class=\"can\">", "</ul>");
        let lines = list.split("<li").skip(1);
        let text = |line| between(line, ">", "<").to_owned();
        lines.map(text).collect::<Vec<_>>()
    };
    let base = "id = \"all\"\napi = 1\nname = \"All\"\nupdate = \"1h\"\n";
    assert_eq!(card(base), ["Only draws its picture"]);
    assert_eq!(card(RATES), ["Asks api.frankfurter.dev"]);
    let scripted = Rights {
        script: true,
        ..Rights::default()
    };
    news(&world, |news| news.list.entries[0].may = scripted);
    assert!(get(&world, "/catalog").contains("<li>Only draws its picture</li>"));
    let input = "[[input]]\nkey = \"message\"\ntype = \"text\"\nlabel = \"Message\"\n";
    let uses = "uses = [\"calendars\", \"weather\", \"photos\"]\n";
    let setting = |key: &str, more: &str| {
        format!("[[settings]]\nkey = \"{key}\"\nlabel = \"Label\"\n{more}\n")
    };
    let source = |name: &str, from: &str| {
        format!("[[sources]]\nname = \"{name}\"\n{from}\nevery = \"1h\"\n")
    };
    let all = [
        base.to_owned(),
        uses.to_owned(),
        input.to_owned(),
        source(
            "one",
            "url = \"https://api.example.com/\"\nformat = \"json\"",
        ),
        source(
            "two",
            "url = \"http://192.168.1.20/now\"\nformat = \"json\"",
        ),
        source(
            "three",
            "url = \"http://192.168.1.21/now\"\nformat = \"json\"",
        ),
    ];
    let expected = [
        "Asks api.example.com",
        "Reaches a device in your home",
        "Reads your calendars",
        "Knows your place and its weather",
        "Shows photos that you add to it",
        "Keeps what you write on its page",
    ];
    assert_eq!(
        card(&all.concat()),
        expected,
        "the same title stands there once"
    );
    let secret = "type = \"secret\"";
    let script = [
        format!("{base}sites = [\"api.example.com\", \"*.example.org\", \"example.net\"]\n"),
        setting("one", "type = \"address\""),
        setting("token", secret),
        source("feeds", "load = \"load.js\""),
    ]
    .concat();
    let expected = [
        "Needs a key or a password",
        "Asks api.example.com and example.net",
        "Asks every site that ends in .example.org",
        "Asks an address that you enter",
    ];
    assert_eq!(card(&script), expected);
    let optional = script.replace(secret, &format!("{secret}\noptional = true"));
    assert_eq!(card(&optional)[0], "Can use a key or a password");
}

fn entry(id: &str, category: Category, texts: &[(&str, &str, &str)], author: &str) -> Entry {
    let texts = texts.iter();
    let by = |take: fn(&(&str, &str, &str)) -> String| {
        let texts = texts.clone();
        texts.map(|its| (its.0.to_owned(), take(its))).collect()
    };
    Entry {
        id: id.to_owned(),
        category,
        author: author.to_owned(),
        name: by(|its| its.1.to_owned()),
        about: by(|its| its.2.to_owned()),
        ..listed(1).remove(0)
    }
}

#[test]
fn search_and_category_work_together() {
    let rates = [
        ("en", "Rates", "What your money costs in other currencies."),
        ("de", "Kurse", "Was dein Geld in anderen Währungen kostet."),
        ("ru", "Курсы", "Сколько стоят деньги в других валютах."),
        ("tr", "Kurlar", "PARANIN DEĞERİ ILIK"),
    ];
    let mut entries = [
        entry("rates", Category::Finance, &rates, "Mila Brandt"),
        entry(
            "solar",
            Category::Home,
            &[("en", "Solar roof", "What it makes now.")],
            "Henk de Wit",
        ),
        entry(
            "ferry",
            Category::Travel,
            &[("de", "Fähre", "Wann sie fährt.")],
            "Mila Brandt",
        ),
    ];
    let asks = |whom: &str| Asks {
        whom: whom.to_owned(),
        host_from: None,
        settings: Vec::new(),
        language: false,
        units: false,
        by_script: false,
        every_minutes: 60,
    };
    entries[0].may.sites = vec![asks("api.frankfurter.dev")];
    entries[1].may.home = vec![asks("http://192.168.1.20/now")];
    // In the order of the names, of which "Fähre" is the only one that this has.
    let all = ["ferry", "rates", "solar"];
    for (text, category, lang, expected) in [
        ("", None, "en", &all[..]),
        ("  ", None, "en", &all),
        ("rates", None, "en", &["rates"]),
        ("RATES", None, "ru", &["rates"]),
        ("money other", None, "en", &["rates"]),
        ("money roof", None, "en", &[]),
        ("деньги", None, "ru", &["rates"]),
        ("ДЕНЬГИ", None, "ru", &["rates"]),
        ("деньги", None, "en", &[]),
        ("währungen", None, "de", &["rates"]),
        ("mila", None, "en", &["ferry", "rates"]),
        ("finance", None, "ru", &["rates"]),
        ("smart mak", None, "en", &["solar"]),
        ("ılık", None, "tr", &["rates"]),
        ("finance", None, "tr", &["rates"]),
        // By whom it asks and by its id, which an address or a link may have named.
        ("frankfurter.dev", None, "ru", &["rates"]),
        ("solar 192.168", None, "en", &["solar"]),
        ("ferr", None, "de", &["ferry"]),
        // First what is called like that.
        ("a", None, "en", &["rates", "solar", "ferry"]),
        ("", Some(Category::Travel), "en", &["ferry"]),
        ("mila", Some(Category::Travel), "en", &["ferry"]),
        ("roof", Some(Category::Travel), "en", &[]),
        // The only language that it has counts everywhere.
        ("fähre", None, "ru", &["ferry"]),
    ] {
        let found = find(&entries, text, category, lang);
        let found: Vec<_> = found.iter().map(|its| &*its.id).collect();
        assert_eq!(found, expected, "{text} {category:?} {lang}");
    }

    let world = with(30);
    let html = get(&world, "/catalog?q=plugin+1&category=weather");
    let found = names(&html);
    assert_eq!(found.len(), 5, "{found:?}");
    assert!(html.contains("value=\"plugin 1\""));
    // More than 100 letters are cut.
    let long = "plugin ".repeat(20) + "nowhere";
    let html = get(&world, &format!("/catalog?q={}", long.replace(' ', "+")));
    assert_eq!(names(&html).len(), 30);
    assert!(!html.contains("nowhere"));
}

#[test]
fn the_order_is_that_of_the_names_that_people_see() {
    let world = with(8);
    news(&world, |news| {
        let named = [
            ("a", "Zeit", "Clock"),
            ("b", "Öl", "oil"),
            ("c", "Post", "Mail"),
            ("d", "Ostern", "Easter"),
            ("e", "\u{200b}", "\u{200b}"), // nobody sees it, so its id stands there
        ];
        news.list.entries = named
            .map(|(id, de, en)| entry(id, Category::Other, &[("de", de, ""), ("en", en, "")], "A"))
            .into();
    });
    for (lang, expected) in [
        ("en", ["Clock", "e", "Easter", "Mail", "oil"]),
        ("de", ["e", "Öl", "Ostern", "Post", "Zeit"]),
    ] {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        for address in ["/plugins", "/catalog"] {
            assert_eq!(names(&get(&world, address)), expected, "{lang} {address}");
        }
    }
}

#[test]
fn only_categories_with_entries_stand_there() {
    let world = with(40);
    let html = get(&world, "/catalog?category=weather");
    let row = between(&html, "<nav class=\"kinds\"", "</nav>");
    let links: Vec<_> = row.split("<a ").skip(1).collect();
    assert_eq!(links.len(), 4, "{row}");
    for (link, (address, name, count)) in links.iter().zip([
        ("/catalog", "All", 40),
        ("/catalog?category=calendar", "Calendar", 13),
        ("/catalog?category=weather", "Weather", 14),
        ("/catalog?category=news", "News", 13),
    ]) {
        assert!(link.contains(&format!("href=\"{address}\"")), "{link}");
        assert!(
            words(&format!("<a {link}")).starts_with(&format!("{name} {count}")),
            "{link}"
        );
        assert_eq!(link.contains("aria-current=\"true\""), name == "Weather");
    }
    assert_eq!(names(&html).len(), 14);
    // The numbers are those of the search.
    let html = get(&world, "/catalog?q=number+27+shows&category=weather");
    let row = words(between(&html, "<nav class=\"kinds\"", "</nav>"));
    assert!(
        row.contains("All 1") && row.contains("Weather 0") && row.contains("Calendar 1"),
        "{row}"
    );
    assert!(
        html.contains("href=\"/catalog?q=number+27+shows\""),
        "{html}"
    );
    // A chosen one without any of what is found gives way, or it would hide the others.
    let html = get(&world, "/catalog?q=number+27+shows&category=weather");
    assert_eq!(names(&html), ["Plugin 27"]);
    assert!(html.contains("href=\"/catalog?q=number+27+shows\" aria-current=\"true\""));
    let unknown = get(&world, "/catalog?category=weapons");
    assert!(unknown.contains("href=\"/catalog\" aria-current=\"true\""));
}

#[test]
fn a_page_out_of_range_shows_the_nearest() {
    let world = with(100);
    let mut all: Vec<_> = (1..=100).map(|number| format!("Plugin {number}")).collect();
    all.sort();
    for (page, number) in [
        ("", 1),
        ("&page=1", 1),
        ("&page=2", 2),
        ("&page=0", 1),
        ("&page=4", 4),
        ("&page=99", 4),
        ("&page=99999999999999999999999", 1),
        ("&page=x", 1),
    ] {
        let html = get(&world, &format!("/catalog?q=plugin{page}"));
        assert!(
            html.contains(&format!("Page {number} of 4")),
            "{page}: {html}"
        );
        let shown = all.chunks(30).nth(number - 1).unwrap();
        assert_eq!(names(&html), shown);
        let here = match number {
            1 => "/catalog?q=plugin".to_owned(),
            _ => format!("/catalog?q=plugin&page={number}"),
        };
        assert!(
            html.contains(&format!("name=\"back\" value=\"{here}\"")),
            "{html}"
        );
        let back = format!("href=\"/catalog?q=plugin&page={}\"", number - 1);
        assert_eq!(html.contains(&back), number > 2, "{page}");
        assert_eq!(html.contains(">Back</a>"), number > 1, "{page}");
        let next = format!("href=\"/catalog?q=plugin&page={}\"", number + 1);
        assert_eq!(html.contains(&next), number < 4, "{page}");
    }
    assert!(!get(&with(30), "/catalog").contains("Page 1"));
}

#[test]
fn nothing_found_shows_a_way_on() {
    let html = get(&with(3), "/catalog?q=%3Cb%3E+nothing&category=weather");
    let said = words(&html);
    assert!(said.contains("No plugin fits “<b> nothing”."), "{said}");
    assert!(html.contains("<a class=\"do\" href=\"/catalog\">Show all</a>"));
    assert!(html.contains("href=\"/install\">From a link or a file</a>"));
    assert!(names(&html).is_empty());
    let empty = words(&get(&with(0), "/catalog"));
    assert!(empty.contains("There is no plugin here yet."));
}

#[test]
fn an_installed_one_stays_in_the_list() {
    let world = with(3);
    let manifest = RATES.replace("\"rates\"", "\"plugin-2\"");
    have(&world, plugin(&manifest, RATES_TEXTS), None);
    let html = get(&world, "/catalog");
    assert!(html.contains("<h1>More plugins</h1>"));
    assert!(html.contains("<p class=\"up\"><a href=\"/plugins\">Plugins</a></p>"));
    let cards: Vec<_> = html.split("<li><div class=\"pic\">").skip(1).collect();
    assert_eq!(cards.len(), 3);
    for (number, card) in (1..).zip(cards) {
        assert_eq!(card.contains("<p class=\"has\">Installed</p>"), number == 2);
        assert_eq!(card.contains("/install/listed"), number != 2);
    }
}

#[test]
fn the_whole_list_can_be_late_too() {
    let world = with(0);
    news(&world, |news| news.is_asking = true);
    assert!(words(&get(&world, "/catalog")).contains("The panel is loading the list."));
    news(&world, |news| {
        (news.is_asking, news.is_silent) = (false, true)
    });
    let html = get(&world, "/catalog");
    assert!(words(&html).contains("The list does not come now"));
    assert!(html.contains("method=\"post\" action=\"/catalog/look\""));
    world.calls();
    assert_eq!(world.post("/catalog/look", "to=catalog").next(), "/catalog");
    assert_eq!(world.post("/catalog/look", "").next(), "/plugins#others");
    assert_eq!(
        world.post("/catalog/look", "to=//evil.example").next(),
        "/plugins#others"
    );
    assert_eq!(world.calls(), [(); 3].map(|()| Call::Look(Look::Now)));
}

#[test]
fn the_search_leaves_no_trace() {
    let world = with(30);
    world.is_slow.store(true, Ordering::SeqCst);
    get(&world, "/catalog?q=plugin&category=weather&page=2");
    assert_eq!(world.calls(), []);
}
