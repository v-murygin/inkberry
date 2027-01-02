//! The pages for plugins by other people: a link or a file, what is seen before installing, and
//! the page of an installed one.

#[path = "common/site.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::http::StatusCode;
use inkberry::job::confine::CONFINES;
use inkberry::others::disk::Aside;
use inkberry::others::{Fault, Follow, From, Look, Newer, News, Offer, Seen, Source, Staged, Why};
use inkberry::plugins::Refused;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::web::pages::others::{Before, Check, before, origin};
use inkberry_core::manifest::Manifest;
use inkberry_core::rights::{Key, Rights};
use inkberry_core::settings::Screen;

use common::{
    Call, Offered, RATES, RATES_PLACE, RATES_TEXTS, World, between, from_file, from_link, have,
    page, plugin, setup, with_inputs, words,
};

const LINK: &str = "https://github.com/mila-example/inkberry-rates";
const LIST: &str = "/plugins";

fn world() -> World {
    let world = World::new(setup());
    world.is_real.store(true, Ordering::SeqCst);
    world
}

fn encoded(fields: &[(&str, &str)]) -> String {
    let mut form = form_urlencoded::Serializer::new(String::new());
    form.extend_pairs(fields).finish()
}

/// Pastes a link and gives the address of its check.
fn paste(world: &World, link: &str) -> String {
    let answer = world.post("/install/link", &encoded(&[("link", link)]));
    let address = answer.next().to_owned();
    let token = address.strip_prefix("/install/").unwrap();
    assert!(token.len() >= 32, "{token}");
    address
}

/// The page to which an address leads in the end.
fn follow(world: &World, address: &str) -> (String, String) {
    let mut address = address.to_owned();
    for _ in 0..4 {
        let answer = world.get(&address);
        if answer.status != StatusCode::SEE_OTHER {
            return (address, page(&answer));
        }
        address = answer.next().to_owned();
    }
    panic!("{address} leads on and on");
}

/// The word of the form that says which version the page has shown.
fn seen(html: &str) -> &str {
    between(html, "name=\"seen\" value=\"", "\"")
}

fn offers(world: &World, offers: Vec<Offered>) {
    *world.offers.lock().unwrap() = Ok(offers);
}

fn offer(manifest: &str, source: Source) -> Offered {
    (Ok(Arc::new(plugin(manifest, RATES_TEXTS))), source)
}

fn fails(world: &World, fault: Fault) {
    *world.offers.lock().unwrap() = Err(fault);
}

fn pass(world: &World, seconds: u64) {
    world.now.lock().unwrap().steady += Duration::from_secs(seconds);
}

fn answer_late(world: &World) {
    let late = std::mem::take(&mut *world.late.lock().unwrap());
    late.into_iter().for_each(|answer| answer());
}

/// A check that has found these, for the functions of the pages.
fn check(world: &World, offers: Vec<Offered>) -> Check {
    let plugins = world.state.lock().unwrap().data.join("plugins");
    let aside = Aside::new(&plugins).unwrap();
    let offers = offers.into_iter().map(|(plugin, source)| Offer {
        plugin,
        folder: aside.folder().join("0"),
        source,
        picture: OnceLock::new(),
    });
    let offers = offers.collect();
    Check {
        token: "0a".to_owned(),
        from: RATES_PLACE.to_owned(),
        up: "/install".to_owned(),
        staged: Some(Arc::new(Staged::new(aside, offers))),
    }
}

/// The page before installing this one, on a computer that shuts plugins in or does not.
fn seen_before(world: &World, offered: Offered, confines: bool) -> String {
    let check = check(world, vec![offered]);
    let its = Before {
        check: &check,
        offer: 0,
        drawn: Ok(true),
        refused: None,
        confines,
    };
    before(&world.visit("install/0a/0"), &its).replace("&#x2f;", "/")
}

#[test]
fn a_link_leads_to_the_page_before() {
    let world = world();
    let forms = page(&world.get("/install"));
    assert!(forms.contains("<h1>From a link or a file</h1>"));
    assert!(forms.contains("method=\"post\" action=\"/install/link\""));
    assert!(forms.contains("aria-current=\"page\">Plugins"), "{forms}");

    world.is_slow.store(true, Ordering::SeqCst);
    let address = paste(&world, &format!("  {LINK} "));
    assert_eq!(world.calls(), [Call::Check(LINK.to_owned())]);
    let reading = world.get(&address);
    assert_eq!(reading.status, StatusCode::OK);
    assert!(words(&reading.text()).contains("Loading the plugin"));
    assert!(page(&reading).contains(&format!("<b>{RATES_PLACE}</b>")));

    answer_late(&world);
    assert_eq!(world.get(&address).next(), format!("{address}/0"));
    let (_, html) = follow(&world, &address);
    let said = words(&html);
    for part in [
        "Install “Rates”?",
        "What your money costs in other currencies.",
        "Asks api.frankfurter.dev",
        "Mila Brandt",
        "github.com/mila-example/inkberry-rates",
        "1.2.0, 14 December 2026",
        "The makers of Inkberry have not looked through this plugin.",
        "Next you choose how it looks and when it shows.",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(html.contains(&format!("src=\"{address}/0/picture\"")));
    assert!(html.contains("<p class=\"up\"><a href=\"/install\">"));
    assert!(html.contains("class=\"do\" href=\"/install\">Cancel<"));
    assert_eq!(world.calls(), [Call::DrawOffer(0)]);
    let picture = world.get(&format!("{address}/0/picture"));
    assert!(picture.body.starts_with(b"\x89PNG"));
    for wrong in ["1", "x", "99999999999999999999"] {
        for end in ["", "/picture"] {
            let status = world.get(&format!("{address}/{wrong}{end}")).status;
            assert_eq!(status, StatusCode::NOT_FOUND, "{wrong}{end}");
        }
    }
}

#[test]
fn a_file_leads_there_too() {
    let world = world();
    offers(
        &world,
        vec![offer(RATES, from_file("rates 汇率.zip", "1a"))],
    );
    let address = world
        .send_file("rates 汇率.zip", "PK\r\n--edg")
        .next()
        .to_owned();
    let file = "file rates 汇率.zip: PK\r\n--edg";
    assert_eq!(world.calls(), [Call::Check(file.to_owned())]);
    let (_, html) = follow(&world, &address);
    let said = words(&html);
    assert!(said.contains("Install “Rates”?") && said.contains("rates 汇率.zip"));
    assert!(!html.contains("github.com"), "{html}");

    // Without script the form has its own button.
    let forms = page(&world.get("/install"));
    let form = between(&forms, "action=\"/install/file\"", "</form>");
    assert!(form.contains("enctype=\"multipart/form-data\""), "{form}");
    assert!(
        form.contains("<noscript><p><button class=\"do\">Check the file</button></p></noscript>")
    );

    world.calls();
    let nothing = world.send_file("", "");
    assert_eq!(nothing.status, StatusCode::UNPROCESSABLE_ENTITY);
    let html = page(&nothing);
    assert!(between(&html, "id=\"file\"", "</form>").contains("No file is chosen"));
    let broken = world.post("/install/file", "no form at all");
    assert!(words(&broken.text()).contains("The plugin did not arrive whole"));
    assert_eq!(world.calls(), []);
}

#[test]
fn a_file_can_be_too_large() {
    let world = world();
    let most = 20 << 20;
    let answer = world.send_file("holiday.zip", &"a".repeat(most + 1));
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let said = words(&answer.text());
    assert!(said.contains("This is too large for a plugin"));
    assert!(said.contains("holiday.zip has more than 20 MB."), "{said}");
    assert_eq!(world.calls(), []);
    assert_eq!(
        world.send_file("a.zip", &"a".repeat(most)).status,
        StatusCode::SEE_OTHER
    );
}

#[test]
fn a_failed_check_keeps_the_link() {
    let world = world();
    let host = "github.com".to_owned();
    fails(&world, Fault::NoPage { host });
    let link = "https://github.com/a/b?x=\"1\"&y=<2>";
    let (_, html) = follow(&world, &paste(&world, link));
    assert!(html.contains("<h2>There is nothing behind this link</h2>"));
    assert!(html.contains("<b>github.com</b> has no such page."));
    let form = between(&html, "id=\"link\"", "</form>");
    assert!(form.contains("value=\"https://github.com/a/b?x=&quot;1&quot;&amp;y=&lt;2&gt;\""));
    assert!(form.contains("aria-invalid=\"true\"") && form.contains(">Check again</button>"));
    assert!(!between(&html, "id=\"file\"", "</form>").contains("answer no"));

    // One that is none is refused at once, and nobody is asked.
    world.calls();
    for text in ["", "hello there"] {
        let answer = world.post("/install/link", &encoded(&[("link", text)]));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(words(&answer.text()).contains("There is no address here"));
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn reading_loads_itself_again() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let address = paste(&world, LINK);
    let html = page(&world.get(&address));
    let still = between(&html, "<noscript>", "</noscript>");
    let again = format!("<meta http-equiv=\"refresh\" content=\"3;url={address}\">");
    assert!(still.contains(&again), "{still}");
    assert!(html.contains("data-again"));
    assert!(html.contains("/js/install.js"));
}

#[test]
fn loading_shows_what_the_list_knows() {
    let world = world();
    news(&world, |news| news.list.entries = common::listed(2));
    let entry = common::listed(2).remove(1);
    world.is_slow.store(true, Ordering::SeqCst);
    let form = encoded(&[("id", &entry.id), ("back", "/catalog?page=2")]);
    let address = world.post("/install/listed", &form).next().to_owned();
    let html = page(&world.get(&address));
    assert!(
        html.contains(&format!("<h1>{}</h1>", entry.name["en"])),
        "{html}"
    );
    assert!(html.contains(&entry.about["en"]));
    assert!(html.contains(&format!("/catalog/{}", entry.picture)));
    assert!(html.contains("href=\"/catalog?page=2\""));
    assert!(html.contains("data-again"));
    // Its name is English, and the page is not.
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    let html = page(&world.get(&address));
    assert!(html.contains("<html lang=\"ru\">") && html.contains("Плагин загружается"));
    assert!(html.contains(&format!("<h1 lang=\"en\">{}</h1>", entry.name["en"])));
}

#[test]
fn the_way_back_stands_on_the_page() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let address = paste(&world, LINK);
    let way = |at: &str| page(&world.get(at));
    for at in ["/install", LIST] {
        assert!(way(at).contains(&format!("<a href=\"{address}\">Loading the plugin")));
    }
    answer_late(&world);
    for at in ["/install", LIST] {
        let html = way(at);
        assert!(html.contains("“Rates” has been read."), "{html}");
        assert!(html.contains(&format!("<a href=\"{address}\">See what it may do</a>")));
    }
    // An installed one needs no way back, and neither does one that is no longer kept.
    let (last, html) = follow(&world, &address);
    let form = encoded(&[("seen", seen(&html))]);
    world.post(&last, &form);
    assert!(!way("/install").contains("has been read"));
    let address = paste(&world, "https://github.com/a/b");
    answer_late(&world);
    world.state.lock().unwrap().sources.clear();
    assert!(way("/install").contains(&address));
    pass(&world, 601);
    assert!(!way("/install").contains(&address));
}

#[test]
fn the_same_link_leads_to_the_same_check() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let address = paste(&world, LINK);
    assert_eq!(paste(&world, LINK), address);
    assert_eq!(world.calls().len(), 1);
    // What has been read before is read once more: the author may have changed it.
    answer_late(&world);
    assert_ne!(paste(&world, LINK), address);
}

#[test]
fn another_link_hears_busy() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    paste(&world, LINK);
    world.calls();
    let other = "https://github.com/a/b";
    let answers = || {
        [
            world.post("/install/link", &encoded(&[("link", other)])),
            world.send_file("a.zip", "PK"),
        ]
    };
    for answer in answers() {
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(words(&answer.text()).contains("The panel is reading another plugin"));
    }
    assert!(page(&answers()[0]).contains(other));
    assert_eq!(world.calls(), []);

    // Whatever has become of the first one, the next link has its turn.
    pass(&world, 361);
    let address = paste(&world, other);
    answer_late(&world);
    assert_eq!(world.get(&address).next(), format!("{address}/0"));
}

/// Its thread has panicked, or the system has refused one.
#[test]
fn a_check_that_nobody_ends_makes_room_for_the_next() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let address = paste(&world, LINK);
    world.late.lock().unwrap().clear();
    let (_, html) = follow(&world, &address);
    assert!(
        html.contains("<h2>The plugin could not be tried</h2>"),
        "{html}"
    );
    assert!(html.contains(&format!("value=\"{LINK}\"")));
    assert_ne!(paste(&world, "https://github.com/a/b"), address);
}

/// What it has read lies in the memory and on the card.
#[test]
fn a_check_goes_without_a_visit() {
    let world = with_inputs("others-kept");
    let plugins = world.state.lock().unwrap().data.join("plugins");
    let count = || fs::read_dir(&plugins).map_or(0, Iterator::count);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    runtime.block_on(async {
        let link = encoded(&[("link", LINK)]);
        let answer = world.send("POST", "/install/link", &link).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        for (seconds, left) in [(590, 1), (20, 0)] {
            pass(&world, seconds);
            tokio::time::sleep(Duration::from_secs(61)).await;
            assert_eq!(count(), left, "after {seconds}");
        }
    });
}

#[test]
fn an_old_page_says_check_again() {
    let world = world();
    let address = paste(&world, LINK);
    let old = |address: &str| {
        for at in [address.to_owned(), format!("{address}/0")] {
            let answer = world.get(&at);
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{at}");
            assert!(words(&answer.text()).contains("This page is out of date"));
        }
        let answer = world.post(&format!("{address}/0"), "seen=none");
        assert!(words(&answer.text()).contains("Check the link or the file again."));
        let picture = world.get(&format!("{address}/0/picture"));
        assert_eq!(picture.status, StatusCode::NOT_FOUND);
    };
    old("/install/00000000000000000000000000000000");
    pass(&world, 599);
    assert_eq!(world.get(&address).status, StatusCode::SEE_OTHER);
    pass(&world, 2);
    old(&address);
    let first = paste(&world, LINK);
    paste(&world, "https://github.com/a/b");
    old(&first);
    assert!(
        !world
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Install(..)))
    );
}

#[test]
fn every_fault_has_its_sentence() {
    let world = world();
    let host = || "github.com".to_owned();
    let name = || "rates.zip".to_owned();
    let at = "2026-12-29T14:40:00Z".parse().ok();
    let version = "999.0.0".parse().ok();
    let faults = [
        (Fault::NoAddress, "There is no address here"),
        (Fault::NoFile, "No file is chosen"),
        (
            Fault::NoPage { host: host() },
            "github.com has no such page",
        ),
        (
            Fault::Incomplete { host: host() },
            "It leads to github.com, but not to the page of one plugin.",
        ),
        (Fault::OtherHost, "The panel cannot read this address"),
        (Fault::OneState, "a single file or state"),
        (
            Fault::NoPlugin { host: host() },
            "The panel opened github.com and found nothing",
        ),
        (
            Fault::NoPluginInFile { name: name() },
            "looked through rates.zip",
        ),
        (
            Fault::NotAnArchive { name: name() },
            "rates.zip is damaged or not a ZIP file",
        ),
        (Fault::NotWhole, "did not arrive whole"),
        (
            Fault::TooLarge {
                name: name(),
                most: 20 << 20,
            },
            "rates.zip has more than 20 MB",
        ),
        (Fault::TooMany { most: 20 }, "at most 20 from one place"),
        (
            Fault::Mistake {
                text: "plugin.toml, line 14: <b>".to_owned(),
                author: Some(LINK.to_owned()),
            },
            "plugin.toml, line 14: <b>",
        ),
        (
            Fault::Mistake {
                text: "x".to_owned(),
                author: None,
            },
            "Send the author these lines:x",
        ),
        (
            Fault::NotDrawn("secret".to_owned()),
            "The plugin could not be tried",
        ),
        (Fault::NotShut, "This plugin cannot run here"),
        (
            Fault::Newer {
                name: "Rates".to_owned(),
                needs: version,
            },
            concat!(
                "“Rates” needs a newer InkberryIt needs at least version 999.0.0, and the panel has ",
                env!("CARGO_PKG_VERSION"),
                "."
            ),
        ),
        (
            Fault::Newer {
                name: "Rates".to_owned(),
                needs: None,
            },
            concat!(
                "It is made for a later version than ",
                env!("CARGO_PKG_VERSION"),
                "."
            ),
        ),
        (
            Fault::BuiltIn {
                id: "weather".to_owned(),
            },
            "calls itself “weather”",
        ),
        (
            Fault::Elsewhere {
                id: "rates".to_owned(),
                name: "Rates".to_owned(),
                whence: RATES_PLACE.to_owned(),
            },
            "Yours comes from github.com/mila-example/inkberry-rates,",
        ),
        (Fault::Full, "The panel can keep no more plugins"),
        (Fault::NeedsScripts, "It needs a Raspberry Pi Zero 2 W"),
        (Fault::Withdrawn(Why::Harmful), "It does harm"),
        (Fault::Withdrawn(Why::Broken), "It no longer works."),
        (
            Fault::Withdrawn(Why::Rights),
            "It uses what belongs to others.",
        ),
        (Fault::Withdrawn(Why::Other), "advise against this plugin"),
        (Fault::Differs, "has changed since it was looked through"),
        (Fault::NoNetwork, "No internet"),
        (
            Fault::Pause {
                host: host(),
                until: at,
            },
            "github.com asks for a pauseToo many questions have come from your home. Try again after 15:40.",
        ),
        (
            Fault::Pause {
                host: host(),
                until: None,
            },
            "Try again in an hour.",
        ),
        (
            Fault::NoAnswer { host: host() },
            "github.com does not answer",
        ),
        (Fault::TooSlow, "did not arrive within 5 minutes"),
        (Fault::Busy, "The panel is reading another plugin"),
        (Fault::CardFull, "no room on the memory card"),
        (Fault::Expired, "This page is out of date"),
        (Fault::Changed, "Meanwhile this plugin has changed"),
        (
            Fault::NotTicked,
            "Tick this if the plugin may reach the device.",
        ),
        (
            Fault::Failed("secret".to_owned()),
            "It could not be installed",
        ),
    ];
    for (fault, sentence) in faults {
        fails(&world, fault.clone());
        for is_file in [false, true] {
            let address = match is_file {
                false => paste(&world, LINK),
                true => world.send_file("rates.zip", "PK").next().to_owned(),
            };
            let (_, html) = follow(&world, &address);
            let form = if is_file {
                "id=\"file\""
            } else {
                "id=\"link\""
            };
            let form = between(&html, form, "</form>");
            let said = words(&format!("<{form}")); // it begins in a tag
            let said = said.split("Check the link").next().unwrap();
            assert!(said.contains(sentence), "{fault:?}: {said}");
            assert!(!said.contains("{{") && !said.contains("secret"), "{said}");
        }
    }
    let (_, html) = follow(&world, &paste(&world, LINK));
    assert!(html.contains("role=\"alert\""));

    world.state.lock().unwrap().setup.settings.twelve_hours = true;
    let (host, until) = (host(), at);
    fails(&world, Fault::Pause { host, until });
    let (_, html) = follow(&world, &paste(&world, LINK));
    assert!(html.contains("Try again after 3:40\u{202f}PM."), "{html}");
}

/// A manifest without anything that may do something, and with these lines.
fn made(lines: &str) -> String {
    let (keys, tables) = match lines.find('[') {
        Some(start) if !lines[..start].contains('=') => ("", lines),
        _ => lines.split_once("\n\n").unwrap_or((lines, "")),
    };
    format!("id = \"made\"\napi = 1\nname = \"Made\"\nupdate = \"1h\"\n{keys}\n\n{tables}")
}

const CITY: &str = r#"
[[settings]]
key = "city"
label = "City"
type = "text"
default = ""
"#;

#[test]
fn the_page_says_what_it_may_do() {
    let world = world();
    let source = |url: &str, every: &str| {
        format!(
            "{CITY}\n[[sources]]\nname = \"one\"\nurl = \"{url}\"\nformat = \"json\"\nevery = \"{every}\""
        )
    };
    let everything = "Everything else is closed to it: your calendars, your photos, your place, \
                      devices in your home and the internet.";
    for (lines, parts) in [
        (
            String::new(),
            vec!["Only draws its picture", "It asks nobody.", everything],
        ),
        (
            source("https://API.example.com:443/a", "30m"),
            vec![
                "Asks api.example.com",
                "This happens every 30 minutes. The site sees the internet address of your home.",
                "your place, devices in your home and every other site.",
            ],
        ),
        (
            source(
                "https://example.com/?q={{city}}&l={{panel.language}}&u={{panel.units}}",
                "1h",
            ),
            vec![
                "This happens every hour. The site sees the internet address of your home and \
                 what you enter under “City”, the language of the panel and the units of the panel.",
            ],
        ),
        (
            source("http://192.168.1.20/rates.json?of={{city}}", "2h"),
            vec![
                "Reaches a device in your home",
                "http://192.168.1.20/rates.json?of={{city}}, every 2 hours.",
                "It gets what you enter under “City”.",
                "This plugin may ask http://192.168.1.20/rates.json?of={{city}} in my home",
                "your calendars, your photos, your place and the internet.",
            ],
        ),
        (
            source("http://{{city}}/now", "15m"),
            vec![
                "Reaches a device in your home",
                "Only the one that you enter under “City”, every 15 minutes.",
                "This plugin may ask the address that I enter under “City”, also in my home",
                "Some devices do something as soon as they are asked.",
            ],
        ),
        (
            source("https://{{city}}/now", "15m"),
            vec![
                "Asks an address that you enter",
                "Only the one that you enter under “City”, every 15 minutes.",
                "also in my home",
                "devices in your home and every other site.",
            ],
        ),
        (
            "uses = [\"calendars\"]".to_owned(),
            vec!["Reads your calendars", "to it: your photos, your place,"],
        ),
        (
            "uses = [\"weather\", \"place\"]".to_owned(),
            vec![
                "Knows your place and its weather",
                "your photos, devices in",
            ],
        ),
        (
            "uses = [\"place\"]".to_owned(),
            vec!["Knows your place", "your photos, devices in"],
        ),
        (
            "uses = [\"photos\"]".to_owned(),
            vec![
                "Shows photos that you add to it",
                "your calendars, your place,",
            ],
        ),
        (
            "script = \"main.js\"\n\n[[input]]\nkey = \"a\"\ntype = \"list\"\nlabel = \"A\""
                .to_owned(),
            vec![
                "Keeps what you write on its page",
                "Has a small program of its own",
                "It runs closed in, and is stopped if it takes too long.",
            ],
        ),
    ] {
        let html = seen_before(
            &world,
            offer(&made(&lines), from_link(RATES_PLACE, "1a")),
            true,
        );
        let said = words(&html);
        for part in parts {
            assert!(said.contains(part), "{part} in {said}");
        }
        let quiet = "Like every plugin it knows the language, units, country and time zone";
        assert!(said.contains(quiet), "{said}");
        let is_known = lines.contains("weather");
        assert_eq!(
            said.matches("Knows your place").count(),
            usize::from(lines.contains("place") || is_known)
        );
    }

    // In the language of the phone, with the labels of the plugin.
    let mut visit = world.visit("install/0a/0");
    visit.lang = "ru".to_owned();
    let found = check(&world, vec![offer(RATES, from_link(RATES_PLACE, "1a"))]);
    let its = Before {
        check: &found,
        offer: 0,
        drawn: Ok(true),
        refused: None,
        confines: true,
    };
    let said = words(&before(&visit, &its));
    for part in [
        "Курсы",
        "Сколько стоят деньги",
        "«Единица»",
        "«Стоит, через запятую»",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
}

#[test]
fn the_page_promises_only_what_holds() {
    let world = world();
    let script = made("script = \"main.js\"");
    let source = || from_link(RATES_PLACE, "1a");
    for (manifest, has_picture) in [(RATES, true), (&*script, false)] {
        let html = seen_before(&world, offer(manifest, source()), false);
        let said = words(&html);
        for promise in [
            "Everything else is closed",
            "It can do only",
            "closed in",
            "Like every plugin",
        ] {
            assert!(!said.contains(promise), "{promise} in {said}");
        }
        assert!(said.contains("This computer does not shut plugins in."));
        assert!(said.contains("Install only what you trust."));
        assert_eq!(html.contains("/picture\""), has_picture);
        let reason = "There is no picture yet, because this computer would run";
        assert_eq!(said.contains(reason), !has_picture);
        let html = seen_before(&world, offer(manifest, source()), true);
        assert!(html.contains("/picture\"") && html.contains("It can do only what stands here."));
    }
    // One without a sample has no picture anywhere.
    let mut bare = plugin(RATES, RATES_TEXTS);
    bare.samples.clear();
    let html = seen_before(&world, (Ok(Arc::new(bare)), source()), true);
    assert!(words(&html).contains("The plugin has no picture to show."));
    assert!(!html.contains("/picture\""));
    // The same holds for the page of an installed one.
    have(&world, plugin(&script, &[]), Some(source()));
    let visit = world.visit("origin/made");
    let open = words(&origin(&visit, "made", None, false).unwrap());
    assert!(
        open.contains("does not shut plugins in") && !open.contains("closed"),
        "{open}"
    );
    let shut = words(&origin(&visit, "made", None, true).unwrap());
    assert!(shut.contains("Everything else is closed to it"), "{shut}");
}

const HOME: &str = r#"
[[sources]]
name = "roof"
url = "http://192.168.1.20/now"
format = "json"
every = "15m"

[[sources]]
name = "cellar"
url = "http://192.168.1.21/now"
format = "json"
every = "15m"
"#;

#[test]
fn a_device_needs_its_tick() {
    let world = world();
    offers(
        &world,
        vec![offer(&made(HOME), from_link(RATES_PLACE, "1a"))],
    );
    let (address, html) = follow(&world, &paste(&world, LINK));
    for number in ["0", "1"] {
        let field = format!("type=\"checkbox\" name=\"home\" value=\"{number}\" required");
        assert!(html.contains(&field), "{html}");
    }
    world.calls();
    for ticks in ["", "&home=0", "&home=1&home=1", "&home=2&home=0"] {
        let answer = world.post(&address, &format!("seen=none{ticks}"));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{ticks}");
        let html = page(&answer);
        assert!(html.contains("role=\"alert\">Tick this if the plugin may reach the device."));
        assert!(html.contains("<h1>Install “Made”?</h1>"));
    }
    assert!(
        !world
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Install(..)))
    );
    world.post(&address, "seen=none&home=0&home=1").next();
    assert_eq!(
        world.calls(),
        [Call::Install("made".to_owned(), Seen::Nothing)]
    );
}

#[test]
fn more_rights_stand_first() {
    let world = world();
    let old = from_link(RATES_PLACE, "1a");
    have(&world, plugin(RATES, RATES_TEXTS), Some(old.clone()));
    let next = |more: &str, uses: &str| {
        let manifest = RATES
            .replace("1.2.0", "2.0.0")
            .replace("update =", &format!("{uses}\nupdate ="));
        offer(&(manifest + more), from_link(RATES_PLACE, "2b"))
    };
    let news = "\n[[sources]]\nname = \"news\"\nurl = \"https://news.example.org/\"\nformat = \"json\"\nevery = \"1h\"\n";
    let html = seen_before(&world, next(news, "uses = [\"calendars\"]"), true);
    let said = words(&html);
    assert!(html.contains("<h1>“Rates” wants to do more</h1>"), "{html}");
    assert!(said.contains("Version 2.0.0 of 14 December 2026. You have 1.2.0."));
    let (new, before) = said.split_once("As before").unwrap();
    assert!(new.contains("Asks news.example.org") && new.contains("Reads your calendars"));
    assert!(!new.contains("frankfurter") && before.contains("Asks api.frankfurter.dev"));
    assert!(!before.contains("news.example.org") && !html.contains("name=\"home\""));
    for part in [
        ">Allow and update<",
        ">Keep yours<",
        "Yours goes on working",
    ] {
        assert!(html.contains(part), "{part}");
    }

    // A device wants its tick again, but only a new one.
    let html = seen_before(&world, next(HOME, ""), true);
    assert_eq!(html.matches("name=\"home\"").count(), 2);
    have(
        &world,
        plugin(&(RATES.to_owned() + HOME), RATES_TEXTS),
        Some(old),
    );
    let html = seen_before(&world, next(HOME, ""), true);
    assert!(!html.contains("name=\"home\""));
    let said = words(&html);
    assert!(said.contains("Update “Rates”?") && said.contains("The same as before:"));
    assert!(said.contains("Its settings, name and hours stay."));
    assert!(html.contains(">Update</button>") && html.contains(">Not now</a>"));
}

#[test]
fn an_update_says_who_has_looked_through_it() {
    let world = world();
    let mut old = from_link(RATES_PLACE, "1a");
    old.listed = true;
    have(&world, plugin(RATES, RATES_TEXTS), Some(old));
    let next = |source: Source| {
        let manifest = RATES
            .replace("1.2.0", "1.3.0")
            .replace("Mila Brandt", "Jo Example");
        words(&seen_before(&world, offer(&manifest, source), true))
    };
    let said = next(from_file("rates.zip", "2b"));
    for part in [
        "Update “Rates”?",
        "Jo Example",
        "The makers of Inkberry have not looked through this plugin.",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    let mut tag = from_link(RATES_PLACE, "2b");
    if let From::Link { place, .. } = &mut tag.from {
        place.follow = Follow::Tag("v1.3.0".to_owned());
    }
    assert!(next(tag).contains("This link leads to exactly this version"));
    let mut listed = from_link(RATES_PLACE, "2b");
    listed.listed = true;
    assert!(next(listed).contains("The makers of Inkberry have looked through this plugin."));
}

#[test]
fn a_withdrawn_one_that_is_not_added_has_a_mark() {
    let world = world();
    let mut source = from_link(RATES_PLACE, "1a");
    source.listed = true;
    have(&world, plugin(RATES, RATES_TEXTS), Some(source));
    let add = "href=\"/plugins/add/rates\"";
    {
        let state = &mut *world.state.lock().unwrap();
        state
            .setup
            .settings
            .screens
            .retain(|its| its.plugin != "rates");
    }
    assert!(page(&world.get(LIST)).contains(add));
    {
        let state = &mut *world.state.lock().unwrap();
        state.problems.push(Problem {
            topic: Topic::Plugin("rates".to_owned()),
            cause: Cause::new(Kind::Withdrawn, "in English"),
            since: None,
            kept: None,
        });
        let news = Arc::make_mut(&mut state.news);
        news.withdrawn.insert("rates".to_owned(), Why::Harmful);
    }
    let html = page(&world.get(LIST));
    assert!(html.contains("“Rates”: better to delete it"), "{html}");
    let card = between(&html, "/samples/rates", "</li>");
    assert!(
        card.contains("popovertarget=\"why-") && !card.contains(add),
        "{card}"
    );
    assert!(card.contains("href=\"/origin/rates\""), "{card}");
    // The makers do not say two things at once.
    let said = words(&world.get("/origin/rates").text());
    assert!(said.contains("The makers of Inkberry advise against this plugin"));
    assert!(!said.contains("The makers of Inkberry have looked through this plugin."));
}

#[test]
fn the_page_fits_the_version() {
    let world = world();
    let place = |sha: &str| from_link(RATES_PLACE, sha);
    let versioned = |version: &str| RATES.replace("1.2.0", version);
    let none = RATES.replace("version = \"1.2.0\"\n", "");
    have(&world, plugin(RATES, RATES_TEXTS), Some(place("1a")));
    let same = "It has changed since you installed it, with the same version number 1.2.0.";
    let moved = "Until now it came from github.com/mila-example/inkberry-rates. \
                 From now on it comes from github.com/other/rates.";
    let other = from_link("github.com/other/rates", "1a");
    for (manifest, source, lead) in [
        (
            &*versioned("1.10.0"),
            place("2b"),
            "Version 1.10.0 of 14 December 2026. You have 1.2.0.",
        ),
        (
            &*none,
            place("2b"),
            "It has changed since you installed it.",
        ),
        (RATES, place("2b"), same),
        (
            &*versioned("1.1.0"),
            place("2b"),
            "This is version 1.1.0, which is older than yours. You have 1.2.0.",
        ),
        (RATES, other, moved),
        (
            RATES,
            from_file("rates.zip", "2b"),
            "with the same version number 1.2.0. Until now it came from \
             github.com/mila-example/inkberry-rates. From now on it comes from rates.zip.",
        ),
    ] {
        offers(&world, vec![offer(manifest, source)]);
        let (_, html) = follow(&world, &paste(&world, LINK));
        let html_lead = words(between(&html, "<p class=\"lead\">", "</p>"));
        assert!(html_lead.ends_with(lead), "{html_lead}");
        assert!(html.contains("<h1>Update “Rates”?</h1>"));
        assert!(html.contains("/samples/rates") && html.contains("/0/picture"));
        assert_eq!(seen(&html), "1a");
    }
    // Capitals and the branch do not matter.
    let same_place = [
        place("1a"),
        from_link("github.com/Mila-Example/Inkberry-Rates", "1a"),
    ];
    for source in same_place {
        offers(&world, vec![offer(RATES, source)]);
        let (address, html) = follow(&world, &paste(&world, LINK));
        assert_eq!(address, "/origin/rates?have");
        assert!(words(&html).contains("You have this version already."));
    }

    // One that was copied by hand becomes one with updates.
    world
        .state
        .lock()
        .unwrap()
        .sources
        .insert("rates".to_owned(), None);
    offers(&world, vec![offer(RATES, place("1a"))]);
    let (_, html) = follow(&world, &paste(&world, LINK));
    let lead = words(between(&html, "<p class=\"lead\">", "</p>"));
    assert_eq!(
        lead,
        "Until now it was put there by hand. From now on it comes from github.com/mila-example/inkberry-rates."
    );
    assert_eq!(seen(&html), "by-hand");
}

#[test]
fn installing_leads_to_adding() {
    let world = world();
    let (address, html) = follow(&world, &paste(&world, LINK));
    world.calls();
    let form = encoded(&[("seen", seen(&html))]);
    let answer = world.post(&address, &form);
    assert_eq!(answer.next(), "/plugins/add/rates?installed");
    assert_eq!(
        world.calls(),
        [Call::Install("rates".to_owned(), Seen::Nothing)]
    );
    let html = page(&world.get(answer.next()));
    assert!(html.contains("<h1>Add “Rates”</h1>"));
    assert!(html.contains("It is installed. Choose how it looks and when it shows, then add it."));
    let cancel = "href=\"/plugins\">Cancel</a>";
    assert!(html.contains("href=\"/plugins\">Not now</a>") && !html.contains(cancel));
    assert!(!html.contains("The other plugins from there"));
    let usual = page(&world.get("/plugins/add/rates"));
    assert!(usual.contains(cancel) && !usual.contains("It is installed."));
}

#[test]
fn the_same_install_twice_leads_to_the_same_page() {
    let world = world();
    let (address, _) = follow(&world, &paste(&world, LINK));
    let first = world.post(&address, "seen=none").next().to_owned();
    world.calls();
    assert_eq!(world.post(&address, "seen=none").next(), first);
    assert_eq!(world.calls(), []);
}

#[test]
fn updating_leads_back_with_a_word() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    for (version, word) in [
        ("version = \"1.3.0\"", "Updated to 1.3.0."),
        ("", "Updated."),
    ] {
        let manifest = RATES.replace("version = \"1.2.0\"", version);
        offers(
            &world,
            vec![offer(&manifest, from_link(RATES_PLACE, version))],
        );
        let (address, html) = follow(&world, &paste(&world, LINK));
        let form = encoded(&[("seen", seen(&html))]);
        for _ in 0..2 {
            let answer = world.post(&address, &form);
            assert_eq!(answer.next(), "/plugins?updated=rates");
            let html = page(&world.get(answer.next()));
            let said = between(&html, "role=\"status\"><div><p>", "</p>");
            assert_eq!(said, word);
        }
    }
}

#[test]
fn a_failed_install_changes_nothing() {
    let world = world();
    let (address, html) = follow(&world, &paste(&world, LINK));
    let form = encoded(&[("seen", seen(&html))]);
    for (fault, sentence) in [
        (
            Fault::Changed,
            "Meanwhile this plugin has changedLook at it once more.",
        ),
        (
            Fault::Failed("in English".to_owned()),
            "Your plugins are as before.",
        ),
        (Fault::CardFull, "There is no room on the memory card"),
    ] {
        *world.installed.lock().unwrap() = Err(fault);
        let answer = world.post(&address, &form);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        let html = page(&answer);
        let said = words(&html);
        assert!(
            said.contains(sentence) && said.contains("Install “Rates”?"),
            "{said}"
        );
        assert!(!said.contains("in English") && html.contains("name=\"seen\""));
    }
    // One that cannot be drawn is not installed.
    *world.installed.lock().unwrap() = Ok(());
    let text = "template.html: no such text".to_owned();
    *world.offer_drawn.lock().unwrap() = Err(Fault::Mistake { text, author: None });
    let (address, html) = follow(&world, &paste(&world, LINK));
    let said = words(&html);
    assert!(said.contains("Rates") && said.contains("There is a mistake in this plugin"));
    assert!(html.contains(">Another plugin</a>") && !html.contains("name=\"seen\""));
    world.calls();
    let answer = world.post(&address, &form);
    assert!(words(&answer.text()).contains("template.html: no such text"));
    assert!(
        !world
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Install(..)))
    );
}

#[test]
fn several_plugins_are_chosen_from() {
    let world = world();
    let place = |sha: &str| from_link(RATES_PLACE, sha);
    let other = RATES
        .replace("\"rates\"", "\"moon\"")
        .replace("t:name", "Moon");
    have(&world, plugin(RATES, RATES_TEXTS), Some(place("1a")));
    let text = "plugin.toml, line 3".to_owned();
    let author = Some("https://github.com/mila-example/inkberry-rates".to_owned());
    let mut broken = place("3c");
    if let From::Link { place, .. } = &mut broken.from {
        place.folder = "plugins/tides".to_owned();
    }
    offers(
        &world,
        vec![
            offer(RATES, place("1a")),
            offer(&other, place("2b")),
            (Err(Fault::Mistake { text, author }), broken),
            offer(RATES, place("4d")),
        ],
    );
    let (address, html) = follow(&world, &paste(&world, LINK));
    assert!(html.contains("<h1>Which plugin?</h1>"));
    let cards: Vec<_> = html.split("<li><div class=\"pic\">").skip(1).collect();
    assert_eq!(cards.len(), 4);
    assert!(cards[0].contains("Installed already") && !cards[0].contains("href="));
    let button = format!("href=\"{address}/1\" aria-label=\"Install: Moon\">Install<");
    assert!(cards[1].contains(&button), "{}", cards[1]);
    assert!(cards[2].contains("<h3>tides</h3>") && !cards[2].contains(&address));
    assert!(words(cards[2]).contains("The author can be reached at github.com/mila-example/"));
    assert!(words(cards[2]).contains("There is a mistake in this plugin"));
    assert!(cards[3].contains(&format!(
        "href=\"{address}/3\" aria-label=\"Update: Rates\">Update<"
    )));
    let (_, html) = follow(&world, &format!("{address}/1"));
    assert!(html.contains(&format!(
        "<p class=\"up\"><a href=\"{address}\">Which plugin?</a>"
    )));
    assert_eq!(world.get(&format!("{address}/2")).next(), address);
}

#[test]
fn one_of_several_leads_back_to_the_others() {
    let world = world();
    let other = RATES.replace("\"rates\"", "\"moon\"");
    let both = [RATES, &*other].map(|its| offer(its, from_link(RATES_PLACE, its)));
    offers(&world, both.to_vec());
    let (address, _) = follow(&world, &paste(&world, LINK));
    let token = address.strip_prefix("/install/").unwrap();
    let answer = world.post(&format!("{address}/0"), "seen=none");
    assert_eq!(
        answer.next(),
        format!("/plugins/add/rates?installed&rest={token}")
    );
    let html = page(&world.get(answer.next()));
    let back = format!("<a href=\"{address}\">The other plugins from there</a>");
    assert!(html.contains(&back), "{html}");
    let (_, html) = follow(&world, &address);
    assert!(html.contains("Installed already"));
    // Only a token makes an address.
    let html = page(&world.get("/plugins/add/rates?installed&rest=//evil.example"));
    assert!(!html.contains("evil"));
}

fn news(world: &World, change: impl FnOnce(&mut News)) {
    let mut state = world.state.lock().unwrap();
    change(Arc::make_mut(&mut state.news));
}

#[test]
fn the_page_of_an_installed_one() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let html = page(&world.get("/origin/rates"));
    let said = words(&html);
    for part in [
        "What your money costs in other currencies.",
        "Asks api.frankfurter.dev",
        "Mila Brandt",
        "1.2.0, 14 December 2026",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(html.contains("<h1>Rates</h1>") && html.contains("/samples/rates"));
    let link =
        "<a href=\"https://github.com/mila-example/inkberry-rates\" rel=\"noopener noreferrer\">";
    assert!(html.contains(link), "{html}");
    let look = "method=\"post\" action=\"/origin/rates/look\"";
    assert!(html.contains(look) && html.contains(">Look for a new version</button>"));

    let answer = world.post("/origin/rates/look", "");
    assert_eq!(answer.next(), "/origin/rates?looked");
    assert_eq!(world.calls(), [Call::Look(Look::One("rates".to_owned()))]);
    let looked = || words(&world.get("/origin/rates?looked").text());
    assert!(looked().contains("You have the newest version."));
    assert!(!said.contains("You have the newest version."));
    news(&world, |news| {
        news.silent.insert("rates".to_owned());
    });
    assert!(looked().contains("github.com does not answer now, so nobody knows"));
    news(&world, |news| {
        news.gone.insert("rates".to_owned());
    });
    assert!(words(&world.get("/origin/rates").text()).contains("Its page is no longer there."));
    news(&world, |news| {
        *news = News::default();
        let version = "1.3.0".parse().ok();
        news.newer.insert("rates".to_owned(), Newer { version });
        news.withdrawn.insert("rates".to_owned(), Why::Broken);
    });
    let html = page(&world.get("/origin/rates?looked"));
    let update = "method=\"post\" action=\"/origin/rates/update\"><button class=\"do main\">Update to 1.3.0<";
    assert!(
        html.contains(update) && !html.contains("newest version"),
        "{html}"
    );
    assert!(
        words(&html)
            .contains("The makers of Inkberry advise against this pluginIt no longer works.")
    );

    let address = world.post("/origin/rates/update", "").next().to_owned();
    assert_eq!(world.calls(), [Call::Check("newer rates".to_owned())]);
    let (_, html) = follow(&world, &address);
    assert!(html.contains("<h1>Rates</h1>"), "the same files: {html}");
    offers(&world, vec![offer(RATES, from_link(RATES_PLACE, "2b"))]);
    let address = world.post("/origin/rates/update", "").next().to_owned();
    let (_, html) = follow(&world, &address);
    assert!(
        html.contains("<p class=\"up\"><a href=\"/plugins\">Plugins</a>"),
        "{html}"
    );

    // The built-in ones and unknown ones have no such page.
    assert_eq!(
        world.post("/origin/nobody/delete", "").next(),
        LIST,
        "it was pressed twice"
    );
    for id in ["weather", "../photos"] {
        for (method, end) in [
            ("GET", ""),
            ("POST", "/look"),
            ("POST", "/update"),
            ("POST", "/delete"),
        ] {
            let cookies = format!("inkberry={}", world.token);
            let answer = world.ask(method, &format!("/origin/{id}{end}"), &cookies, "");
            let is_harmless = [StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED];
            assert!(
                is_harmless.contains(&answer.status),
                "{method} {id}{end}: {}",
                answer.status
            );
        }
    }
    let calls = world.calls();
    assert!(
        !calls
            .iter()
            .any(|call| matches!(call, Call::Uninstall(_) | Call::Look(Look::One(_))))
    );
}

#[test]
fn a_tag_and_a_file_say_how_a_new_version_comes() {
    let world = world();
    let mut tag = from_link(RATES_PLACE, "1a");
    if let From::Link { place, .. } = &mut tag.from {
        place.follow = Follow::Tag("v1.2.0".to_owned());
    }
    have(&world, plugin(RATES, RATES_TEXTS), Some(tag.clone()));
    let origin = || page(&world.get("/origin/rates"));
    let before = seen_before(
        &world,
        offer(&RATES.replace("\"rates\"", "\"moon\""), tag.clone()),
        true,
    );
    for html in [origin(), before] {
        assert!(words(&html).contains("This link leads to exactly this version"));
        let form = between(&html, "action=\"/install/link\">", "</form>");
        assert!(
            form.contains(&format!("name=\"link\" value=\"{LINK}\"")),
            "{form}"
        );
        assert!(form.contains(">Check github.com/mila-example/inkberry-rates<"));
        assert!(!html.contains("/look\""));
    }
    let put = |source: Source| {
        let sources = &mut world.state.lock().unwrap().sources;
        sources.insert("rates".to_owned(), Some(source));
    };
    put(from_file("rates.zip", "1a"));
    let html = origin();
    let said = words(&html);
    assert!(said.contains("This plugin came as a file. For a new version take the new file."));
    assert!(said.contains("rates.zip") && !html.contains("/look\""));
    // What is in the list follows the list, whichever way it came.
    for source in [tag, from_file("rates.zip", "1a")] {
        put(Source {
            listed: true,
            ..source
        });
        let html = origin();
        assert!(html.contains("/look\"") && !html.contains("exactly this version"));
        assert!(words(&html).contains("The makers of Inkberry have looked through this plugin."));
    }
}

#[test]
fn an_older_version_at_its_place_is_said_only_there() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let version = "1.1.0".parse().unwrap();
    news(&world, |news| {
        news.older.insert("rates".to_owned(), version);
    });
    let html = page(&world.get("/origin/rates"));
    assert!(words(&html).contains("Its page now has version 1.1.0, which is older than yours."));
    assert!(
        html.contains(">Look at it</button>") && html.contains("action=\"/origin/rates/update\"")
    );
    assert!(!page(&world.get(LIST)).contains("1.1.0"));
}

fn copy(id: &str, name: &str) -> Screen {
    Screen {
        id: id.to_owned(),
        plugin: "rates".to_owned(),
        name: Some(name.to_owned()),
        ..Screen::default()
    }
}

#[test]
fn the_question_names_all_copies() {
    let world = with_inputs("question");
    world.is_real.store(true, Ordering::SeqCst);
    let ask = || {
        let html = page(&world.get("/origin/rates"));
        words(between(&html, "role=\"alertdialog\"", "</form>"))
    };
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let one = ask();
    assert!(
        one.contains("Delete “Rates”?")
            && one.contains("Its look, settings and hours are deleted.")
    );
    assert!(
        one.contains("To have it again, you install it again.") && !one.contains("wrote"),
        "{one}"
    );

    // With photos and with something written.
    let own = "uses = [\"photos\"]\nupdate = \"6h\"\n\n[[input]]\nkey = \"a\"\ntype = \"list\"\nlabel = \"A\"\n";
    let own = plugin(&RATES.replace("update = \"6h\"\n", own), RATES_TEXTS);
    have(&world, own, Some(from_link(RATES_PLACE, "1a")));
    {
        let mut state = world.state.lock().unwrap();
        let screens = &mut state.setup.settings.screens;
        screens.retain(|its| its.plugin != "rates");
        screens.extend([copy("rates", "Euro"), copy("other", "Dollar <1>")]);
        state
            .photos
            .insert("other".to_owned(), vec!["1767000000.png".to_owned()]);
    }
    let both = ask();
    assert!(
        both.contains("These are deleted, with their settings and hours: “Euro” and “Dollar <1>”."),
        "{both}"
    );
    assert!(both.contains("The photos that you added are deleted too."));
    assert!(!both.contains("What you wrote"), "{both}");
    let its = serde_json::json!({ "a": [{ "id": 1, "text": "Milk", "done": null }] });
    let state: inkberry_core::Map = serde_json::from_value(its).unwrap();
    world
        .state
        .lock()
        .unwrap()
        .states
        .insert("rates".to_owned(), state);
    assert!(
        ask().contains("What you wrote on its page is deleted too."),
        "{}",
        ask()
    );

    // The page of one copy says that the plugin stays.
    let html = page(&world.get("/plugins/other"));
    assert!(html.contains("It stays installed, under “You can add”."));
    assert!(!page(&world.get("/plugins/photos")).contains("It stays installed"));
}

#[test]
fn deleting_wants_a_post() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let status = world.get("/origin/rates/delete").status;
    assert!([StatusCode::METHOD_NOT_ALLOWED, StatusCode::NOT_FOUND].contains(&status));
    assert_eq!(world.calls(), []);

    *world.installed.lock().unwrap() = Err(Fault::Failed("in English".to_owned()));
    let answer = world.post("/origin/rates/delete", "");
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    let said = words(&answer.text());
    assert!(said.contains("Not saved") && said.contains("Rates") && !said.contains("in English"));

    *world.installed.lock().unwrap() = Ok(());
    world.calls();
    let answer = world.post("/origin/rates/delete", "");
    assert_eq!(world.calls(), [Call::Uninstall("rates".to_owned())]);
    let html = page(&world.get(answer.next()));
    assert!(html.contains("“Rates” is deleted."), "{html}");
    assert!(!html.contains(">Rates</"));
}

#[test]
fn a_hand_copy_has_no_origin_and_can_be_deleted() {
    let world = world();
    have(&world, plugin(RATES, RATES_TEXTS), None);
    let html = page(&world.get("/origin/rates"));
    let said = words(&html);
    assert!(said.contains("Somebody has put it on the memory card by hand."));
    assert!(said.contains("Asks api.frankfurter.dev") && said.contains("1.2.0"));
    assert!(!said.contains("makers of Inkberry") && !html.contains("/look\""));
    let list = page(&world.get(LIST));
    let link = "href=\"/origin/rates\" aria-label=\"Delete: Rates\">Delete<";
    assert!(list.contains(link), "{list}");

    {
        let state = &mut *world.state.lock().unwrap();
        state.refused = vec![Refused {
            id: "tides".to_owned(),
            cause: Cause::new(Kind::Refused, "in English"),
            name: Some("Tides".to_owned()),
            about: None,
            texts: Vec::new(),
        }];
        state.sources = BTreeMap::from([("tides".to_owned(), None)]);
    }
    let list = page(&world.get(LIST));
    assert!(list.contains("href=\"/origin/tides\" aria-label=\"Delete: Tides\">Delete<"));
    let html = page(&world.get("/origin/tides"));
    assert!(html.contains("<h1>Tides</h1>") && html.contains("/origin/tides/delete"));
    world.calls();
    assert!(
        world
            .post("/origin/tides/delete", "")
            .next()
            .starts_with("/plugins?")
    );
    assert_eq!(world.calls(), [Call::Uninstall("tides".to_owned())]);
}

#[test]
fn names_of_strangers_stay_text() {
    let evil = "<script>alert(1)</script>";
    let long = "long ".repeat(1_000);
    let turned = "a\u{202e}b";
    let world = world();
    for name in [evil, &*long, turned, "{{host}} {{x", "\u{2}b\u{3}"] {
        let quoted = serde_json::to_string(name).unwrap();
        let mut manifest = RATES
            .replace("\"t:name\"", &quoted)
            .replace("\"t:about\"", &quoted)
            .replace("\"t:base\"", &quoted);
        let with_author = manifest.replace("\"Mila Brandt\"", &quoted);
        match name.contains(char::is_control) {
            true => assert!(
                Manifest::parse(&with_author).is_err(),
                "no page ever has it"
            ),
            false => manifest = with_author,
        }
        manifest += &format!("\n[credit]\nname = {quoted}\nurl = \"https://example.com/\"\n");
        let source = from_file(name, "2b");
        let mut pages = vec![seen_before(&world, offer(&manifest, source.clone()), true)];
        offers(&world, vec![offer(&manifest, source.clone())]);
        have(&world, plugin(&manifest, &[]), Some(source));
        offers(
            &world,
            vec![
                offer(RATES, from_file(name, "3c")),
                offer(&manifest, from_file(name, "3c")),
            ],
        );
        pages.push(page(&world.get("/origin/rates")));
        pages.push(page(&world.get(LIST)));
        let (address, several) = follow(&world, &paste(&world, LINK));
        pages.push(several);
        pages.push(follow(&world, &format!("{address}/1")).1);
        for fault in [
            Fault::NotAnArchive {
                name: name.to_owned(),
            },
            Fault::Newer {
                name: name.to_owned(),
                needs: None,
            },
            Fault::BuiltIn {
                id: name.to_owned(),
            },
            Fault::Mistake {
                text: name.to_owned(),
                author: Some(name.to_owned()),
            },
        ] {
            fails(&world, fault);
            pages.push(follow(&world, &paste(&world, LINK)).1);
        }
        for html in pages {
            assert!(html.contains("</main>"), "{html}");
            assert!(
                !html.contains("<script>") && !html.contains(turned),
                "{html}"
            );
            assert!(!html.contains(&"long ".repeat(130)), "{html}");
            assert!(!html.contains(['\u{2}', '\u{3}']), "{html}");
        }
    }
}

/// Then its id stands there, and never an empty pair of marks.
#[test]
fn a_name_that_nobody_sees_is_none() {
    let world = world();
    for name in ["\\u200b", "\\u2800 \\ufeff", "\\u3164\\u2060"] {
        let manifest = RATES
            .replace("\"t:name\"", &format!("\"{name}\""))
            .replace("\"Mila Brandt\"", &format!("\"{name}\""));
        let html = seen_before(&world, offer(&manifest, from_link(RATES_PLACE, "1a")), true);
        assert!(html.contains("<h1>Install “rates”?</h1>"), "{html}");
        assert!(!html.contains("Made by"), "{html}");
    }
}

#[test]
fn a_broken_upload_gives_the_place_back() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::time::Instant;

    let world = with_inputs("others-upload");
    let folder: PathBuf = world.state.lock().unwrap().data.join("plugins");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let router = world.router.clone();
    let limits = inkberry::web::Limits::default();
    std::thread::spawn(move || inkberry::web::serve(listener, router, limits));
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "POST /install/file HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n\
         Cookie: inkberry={}\r\nContent-Type: multipart/form-data; boundary=edge\r\n\
         Content-Length: 1000000\r\n\r\n--edge\r\n\
         Content-Disposition: form-data; name=\"archive\"; filename=\"a.zip\"\r\n\r\nPK",
        world.token
    )
    .unwrap();
    let until = |is_so: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !is_so() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let count = || fs::read_dir(&folder).map_or(0, Iterator::count);
    until(&|| count() == 1);
    let link = encoded(&[("link", LINK)]);
    let busy = world.post("/install/link", &link);
    assert_eq!(busy.status, StatusCode::SERVICE_UNAVAILABLE);
    drop(stream);
    until(&|| world.post("/install/link", &link).status == StatusCode::SEE_OTHER);
    until(&|| count() == 1); // that of the link
    assert_eq!(world.calls(), [Call::Check(LINK.to_owned())]);
}

/// Gives the list an entry for this plugin, and the board its files. Gives what a press on the card
/// sends.
fn listed(world: &World, manifest: &str) -> String {
    let place = "github.com/ana-example/plugin-2";
    let mut source = from_link(place, "a2");
    source.listed = true;
    offers(world, vec![offer(manifest, source)]);
    let mut entries = common::listed(2);
    entries[1].id = "rates".to_owned();
    let read = Manifest::parse(manifest).unwrap();
    (entries[1].may, entries[1].key) = (Rights::of(&read), Key::of(&read));
    news(world, |news| news.list.entries = entries);
    let html = page(&world.get("/catalog"));
    let form = html.split("action=\"/install/listed\">").last().unwrap();
    let hash = between(form, "name=\"sha256\" value=\"", "\"");
    encoded(&[("id", "rates"), ("sha256", hash), ("back", "/catalog")])
}

fn as_rates(lines: &str) -> String {
    made(lines).replace("\"made\"", "\"rates\"")
}

const ADDS: &str = "/plugins/add/rates?installed";

#[test]
fn one_press_installs_an_entry() {
    let world = world();
    let form = listed(&world, RATES);
    world.calls();
    world.is_slow.store(true, Ordering::SeqCst);
    let address = world.post("/install/listed", &form).next().to_owned();
    assert_eq!(world.calls(), [Call::Check("listed rates".to_owned())]);
    let html = page(&world.get(&address));
    assert!(html.contains("data-again"), "{html}");
    // Nobody sees another page before it is there, so this one says what it may do.
    for part in [
        "It is installed as soon as it has come",
        "Asks api.frankfurter.dev",
    ] {
        assert!(words(&html).contains(part), "{part}: {html}");
    }
    // The same press again waits for the same.
    assert_eq!(world.post("/install/listed", &form).next(), address);
    assert_eq!(world.calls(), []);

    answer_late(&world);
    assert_eq!(
        world.calls(),
        [Call::Install("rates".to_owned(), Seen::Nothing)]
    );
    for _ in 0..2 {
        assert_eq!(world.get(&address).next(), ADDS);
    }
    let html = words(&page(&world.get(ADDS)));
    assert!(
        html.contains("It is installed. Choose how it looks"),
        "{html}"
    );
    // Neither the button on an old page nor the forms lead to it again.
    assert_eq!(world.post("/install/listed", &form).next(), ADDS);
    assert!(!page(&world.get("/install")).contains(&address));
    assert_eq!(world.calls(), []);
    assert_eq!(world.post("/install/listed", "id=nobody").next(), LIST);
}

/// Only a press installs, and only what the card has shown.
#[test]
fn whatever_the_card_has_not_said_has_its_page_before() {
    let typed = as_rates(TYPED_SOURCE);
    let device = format!("{RATES}{DEVICE}");
    for (case, manifest) in [
        ("no hash", RATES),
        ("another hash", RATES),
        ("other rights", RATES),
        ("another word on the key", RATES),
        ("not listed", RATES),
        ("other files", RATES),
        ("there by hand", RATES),
        ("a typed address", &*typed),
        ("a device", &device),
    ] {
        let world = world();
        let mut form = listed(&world, manifest);
        match case {
            "no hash" => form = "id=rates".to_owned(),
            "another hash" => form = "id=rates&sha256=a1".to_owned(),
            "other rights" => news(&world, |news| news.list.entries[1].may = Rights::default()),
            "another word on the key" => {
                news(&world, |news| news.list.entries[1].key = Some(Key::Needed));
            }
            "not listed" => offers(&world, vec![offer(RATES, from_link(RATES_PLACE, "a2"))]),
            "other files" => {
                let mut source = from_link(RATES_PLACE, "a3");
                source.listed = true;
                offers(&world, vec![offer(RATES, source)]);
            }
            "there by hand" => have(&world, plugin(RATES, RATES_TEXTS), None),
            _ => {}
        }
        world.calls();
        let (address, html) = follow(&world, world.post("/install/listed", &form).next());
        assert!(address.ends_with("/0"), "{case}: {address}");
        assert!(
            html.contains(&format!("method=\"post\" action=\"{address}\"")),
            "{case}"
        );
        let calls = world.calls();
        let is_install = |call: &Call| matches!(call, Call::Install(..));
        assert!(!calls.iter().any(is_install), "{case}: {calls:?}");
    }
}

/// Where nothing shuts a script in, people read that before they install it.
#[test]
fn a_script_is_installed_at_once_only_where_it_is_shut_in() {
    let world = world();
    let form = listed(&world, &as_rates(FEEDS));
    world.is_slow.store(true, Ordering::SeqCst);
    let html = page(&world.get(world.post("/install/listed", &form).next()));
    assert_eq!(html.contains("It is installed as soon as"), CONFINES);
    answer_late(&world);
    world.is_slow.store(false, Ordering::SeqCst);
    let (address, html) = follow(&world, world.post("/install/listed", &form).next());
    match CONFINES {
        true => assert_eq!(address, ADDS),
        false => assert!(
            words(&html).contains("This computer does not shut plugins in."),
            "{html}"
        ),
    }
}

#[test]
fn what_cannot_be_installed_at_once_can_be_tried_again() {
    let world = world();
    let form = listed(&world, RATES);
    *world.installed.lock().unwrap() = Err(Fault::CardFull);
    let (_, html) = follow(&world, world.post("/install/listed", &form).next());
    let again = between(&html, "action=\"/install/listed\">", "</form>");
    assert!(again.contains("name=\"sha256\" value=\"a2\""), "{again}");
    *world.installed.lock().unwrap() = Ok(());
    let (address, _) = follow(&world, world.post("/install/listed", &form).next());
    assert_eq!(address, ADDS);
}

/// The list can change between the press and its failure, and no card has shown the new files.
#[test]
fn trying_again_means_the_files_of_the_card() {
    let world = world();
    let form = listed(&world, RATES);
    *world.installed.lock().unwrap() = Err(Fault::CardFull);
    let address = world.post("/install/listed", &form).next().to_owned();
    news(&world, |news| news.list.entries[1].sha256 = "a3".to_owned());
    let (_, html) = follow(&world, &address);
    let again = between(&html, "action=\"/install/listed\">", "</form>");
    assert!(again.contains("name=\"sha256\" value=\"a2\""), "{again}");
}

/// The board has given up on it, or another check has its place: nobody waits for it any more.
#[test]
fn what_nobody_waits_for_is_not_installed() {
    let world = world();
    let form = listed(&world, RATES);
    world.is_slow.store(true, Ordering::SeqCst);
    let address = world.post("/install/listed", &form).next().to_owned();
    pass(&world, 361);
    assert!(!page(&world.get("/install")).contains(&address));
    world.calls();
    answer_late(&world);
    assert_eq!(world.calls(), []);
}

/// There is no link to paste, and nothing to look for in the forms.
#[test]
fn one_from_the_list_can_be_tried_again() {
    let world = world();
    news(&world, |news| news.list.entries = common::listed(2));
    fails(&world, Fault::NoNetwork);
    let back = "/catalog?category=news&page=2";
    let form = encoded(&[("id", "plugin-2"), ("back", back)]);
    let (address, html) = follow(&world, world.post("/install/listed", &form).next());
    let html = html.replace("&amp;", "&");
    assert!(html.contains("<h1>Plugin 2</h1>") && html.contains("<h2>No internet</h2>"));
    assert!(
        !html.contains("id=\"url\"") && !html.contains("type=\"file\""),
        "{html}"
    );
    let again = between(&html, "action=\"/install/listed\">", "</form>");
    assert!(again.contains("name=\"id\" value=\"plugin-2\""), "{again}");
    assert!(again.contains(&format!("name=\"back\" value=\"{back}\"")));
    assert!(again.contains(">Try again</button>"), "{again}");
    assert!(html.contains(&format!(
        "<p class=\"up\"><a href=\"{back}\">More plugins</a>"
    )));

    // While another one is read, it is the same.
    world.is_slow.store(true, Ordering::SeqCst);
    paste(&world, LINK);
    let busy = world.post("/install/listed", &form);
    assert_eq!(busy.status, StatusCode::SERVICE_UNAVAILABLE);
    let busy = page(&busy);
    assert!(busy.contains("The panel is reading another plugin"));
    assert!(!busy.contains("id=\"url\"") && busy.contains(">Try again</button>"));
    world.late.lock().unwrap().clear();
    world.is_slow.store(false, Ordering::SeqCst);

    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let newer = world.post("/origin/rates/update", "").next().to_owned();
    let (_, html) = follow(&world, &newer);
    assert!(html.contains("<h1>Rates</h1>") && !html.contains("id=\"url\""));
    assert!(
        html.contains("method=\"post\" action=\"/origin/rates/update\""),
        "{html}"
    );
    assert_ne!(address, newer);
}

/// Whoever comes from the third page of the list goes back to it.
#[test]
fn the_way_back_leads_into_the_list() {
    let world = world();
    news(&world, |news| news.list.entries = common::listed(2));
    let up = |back: &str| {
        let form = encoded(&[("id", "plugin-2"), ("back", back)]);
        let (_, html) = follow(&world, world.post("/install/listed", &form).next());
        let html = html.replace("&amp;", "&");
        let up = between(&html, "<p class=\"up\"><a href=\"", "\"").to_owned();
        assert!(
            html.contains(&format!("class=\"do\" href=\"{up}\">Cancel<")),
            "{html}"
        );
        up
    };
    for own in ["/catalog", "/catalog?q=a+b&page=3"] {
        assert_eq!(up(own), own);
    }
    for other in [
        "",
        "//evil.example",
        "/catalogs",
        "https://evil.example/catalog",
    ] {
        assert_eq!(up(other), LIST, "{other}");
    }
}

/// The program finds more addresses than the script knows, like `git@github.com:owner/name.git`.
#[test]
fn the_script_stops_only_an_empty_field() {
    let world = world();
    let html = page(&world.get("/install"));
    assert!(
        between(&html, "id=\"link\"", ">").contains("data-any"),
        "{html}"
    );
    let link = "git@github.com:mila-example/inkberry-rates.git";
    let (_, html) = follow(&world, &paste(&world, link));
    assert!(html.contains("<h1>Install “Rates”?</h1>"));
}

/// Its script asks a site and all below another, and knows two keys with one label.
const DEVICE: &str = "\n[[sources]]\nname = \"meter\"\nurl = \"http://192.168.1.20/now\"\n\
                      format = \"json\"\nevery = \"1h\"\n";
const TYPED_SOURCE: &str = "\n[[settings]]\nkey = \"feed\"\nlabel = \"Feed\"\ntype = \"address\"\n\n\
                            [[sources]]\nname = \"feeds\"\nload = \"load.js\"\nevery = \"1h\"\n";
const FEEDS: &str = "script = \"main.js\"\nsites = [\"api.example.com\", \"*.example.org\"]\n
[[settings]]\nkey = \"token\"\nlabel = \"Token\"\ntype = \"secret\"\n
[[settings]]\nkey = \"other-token\"\nlabel = \"Token\"\ntype = \"secret\"\n
[[sources]]\nname = \"feeds\"\nload = \"load.js\"\nevery = \"1h\"\n";
const TYPED: &str = "\n[[settings]]\nkey = \"feed\"\nlabel = \"Feed\"\ntype = \"address\"\n";

#[test]
fn the_page_says_whom_a_script_asks() {
    let world = world();
    let say = |lines: &str| {
        let html = seen_before(
            &world,
            offer(&made(lines), from_link(RATES_PLACE, "1a")),
            true,
        );
        (words(&html), html)
    };
    let (said, html) = say(FEEDS);
    for part in [
        "Asks api.example.com",
        "Asks every site that ends in .example.org",
        "This happens every hour. The site sees the internet address of your home. \
         The plugin’s own program asks there.",
        "Can send on what you enter",
        "it can send what you enter under “Token”, and also the language, units, country, \
         time zone and size of the panel.",
        "Has a small program of its own",
        "your calendars, your photos, your place, devices in your home and every other site.",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert_eq!(said.matches("Can send on what you enter").count(), 1);
    assert!(!said.contains("*.") && !html.contains("name=\"home\""));

    // An address that a person types can be at home, and needs the tick.
    let (said, html) = say(&format!("{FEEDS}{TYPED}"));
    for part in [
        "Asks an address that you enter",
        "Only the one that you enter under “Feed”, every hour. The plugin’s own program asks there.",
        "This plugin may ask the address that I enter under “Feed”, also in my home",
        "what you enter under “Token” and “Feed”,",
        "your calendars, your photos, your place and every other site.",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(!said.contains("{{") && !said.contains("devices in your home and"));
    assert_eq!(html.matches("name=\"home\"").count(), 1);

    // Without settings it can still say something about the panel.
    let bare = "sites = [\"api.example.com\"]\n
[[sources]]\nname = \"feeds\"\nload = \"load.js\"\nevery = \"1h\"\n";
    let (said, _) = say(bare);
    assert!(said.contains("Can send details of the panel"), "{said}");
    assert!(!said.contains("what you enter"), "{said}");
}

#[test]
fn a_script_is_named_in_every_language() {
    let world = world();
    let lines = format!("{FEEDS}{TYPED}");
    let offers = vec![offer(&made(&lines), from_link(RATES_PLACE, "1a"))];
    let found = check(&world, offers);
    for lang in common::langs() {
        let mut visit = world.visit("install/0a/0");
        visit.lang = lang.to_owned();
        let its = Before {
            check: &found,
            offer: 0,
            drawn: Ok(true),
            refused: None,
            confines: true,
        };
        let said = words(&before(&visit, &its));
        for part in ["api.example.com", ".example.org", "Token", "Feed"] {
            assert!(said.contains(part), "{lang}: {part} in {said}");
        }
        for part in ["{{", "others.may", "*."] {
            assert!(!said.contains(part), "{lang}: {part} in {said}");
        }
    }
}

#[test]
fn a_new_site_of_a_script_stands_first() {
    let world = world();
    let old = from_link(RATES_PLACE, "1a");
    let next = |lines: &str| {
        let html = seen_before(
            &world,
            offer(&made(lines), from_link(RATES_PLACE, "2b")),
            true,
        );
        (words(&html), html)
    };
    have(&world, plugin(&made(FEEDS), &[]), Some(old.clone()));
    let more = FEEDS.replace("sites = [", "sites = [\"news.example.net\", ");
    let (said, _) = next(&more);
    assert!(said.contains("“Made” wants to do more"), "{said}");
    let (new, before) = said.split_once("As before").unwrap();
    assert!(new.contains("Asks news.example.net") && !new.contains("api.example.com"));
    assert!(before.contains("Asks api.example.com") && before.contains("ends in .example.org"));

    // So does an address that a person types, with its tick.
    let (said, html) = next(&format!("{FEEDS}{TYPED}"));
    let (new, _) = said.split_once("As before").unwrap();
    assert!(new.contains("Asks an address that you enter"), "{said}");
    assert!(html.contains("name=\"home\""));

    // The same again is nothing new.
    let (said, _) = next(FEEDS);
    assert!(said.contains("The same as before:"), "{said}");

    // The page of the installed one says it, too, and has no key.
    let visit = world.visit("origin/made");
    let said = words(&origin(&visit, "made", None, true).unwrap());
    assert!(
        said.contains("Asks every site that ends in .example.org"),
        "{said}"
    );
}
