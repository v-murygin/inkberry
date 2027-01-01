//! What a plugin may do, read from its manifest.

use inkberry_core::data::Shared;
use inkberry_core::manifest::Manifest;
use inkberry_core::rights::{Asks, Key, Rights};

const MANIFEST: &str = r#"
id = "rates"
api = 1
name = "Rates"
update = "1h"
uses = ["calendars", "place"]
script = "main.js"

[[settings]]
key = "city"
type = "text"
default = ""

[[settings]]
key = "host"
type = "text"
default = ""

[[input]]
key = "message"
type = "text"
label = "Message"

[[sources]]
name = "rates"
url = "https://api.example.com/{{city}}?u={{panel.units}}&c={{ city }}&l={{panel.language}}"
format = "json"
every = "6h"

[[sources]]
name = "port"
url = "https://api.example.com:8443/"
format = "json"
every = "1h"

[[sources]]
name = "roof"
url = "http://192.168.1.20/rates.json"
format = "json"
every = "5m"

[[sources]]
name = "cellar"
url = "https://nas.lan/{{city}}"
format = "json"
every = "5m"

[[sources]]
name = "own"
url = "https://{{host}}:8080/x?c={{city}}"
format = "json"
every = "5m"
"#;

fn rights(text: &str) -> Rights {
    Rights::of(&Manifest::parse(text).unwrap())
}

fn asks(whom: &str, every_minutes: u32) -> Asks {
    Asks {
        whom: whom.to_owned(),
        host_from: None,
        settings: Vec::new(),
        language: false,
        units: false,
        by_script: false,
        every_minutes,
    }
}

#[test]
fn rights_come_from_the_manifest() {
    let city = || vec!["city".to_owned()];
    let expected = Rights {
        sites: vec![
            Asks {
                settings: city(),
                language: true,
                units: true,
                ..asks("api.example.com", 360)
            },
            asks("api.example.com:8443", 60),
        ],
        home: vec![
            asks("http://192.168.1.20/rates.json", 5),
            Asks {
                settings: city(),
                ..asks("https://nas.lan/{{city}}", 5)
            },
            Asks {
                host_from: Some("host".to_owned()),
                settings: vec!["host".to_owned(), "city".to_owned()],
                ..asks("https://{{host}}:8080/x?c={{city}}", 5)
            },
        ],
        uses: vec![Shared::Calendars, Shared::Place],
        writes: true,
        script: true,
    };
    assert_eq!(rights(MANIFEST), expected);
    assert!(!expected.is_none());
}

/// Those of a plugin with a setting `host` and one source.
fn of_source(url: &str) -> Rights {
    let base = "id = \"a\"\napi = 1\nname = \"A\"\nupdate = \"1h\"\n";
    let setting = "[[settings]]\nkey = \"host\"\ntype = \"text\"\ndefault = \"\"\n";
    let source = format!("name = \"a\"\nurl = \"{url}\"\nformat = \"json\"\nevery = \"1h\"");
    rights(&format!("{base}{setting}[[sources]]\n{source}"))
}

#[test]
fn a_device_is_shown_with_its_whole_address() {
    let url = "http://192.168.1.20:8080/relay/0?turn=on&by={{host}}";
    let device = Asks {
        settings: vec!["host".to_owned()],
        ..asks(url, 60)
    };
    assert_eq!(of_source(url).home, [device]);
}

#[test]
fn a_fixed_https_address_at_home_is_a_device() {
    for url in ["https://10.0.0.7/x", "https://nas.lan", "https://nas:8443/"] {
        let rights = of_source(url);
        assert_eq!((rights.home, rights.sites), (vec![asks(url, 60)], vec![]));
    }
}

#[test]
fn an_https_host_out_of_a_setting_is_a_device() {
    let url = "https://{{host}}/x";
    let device = Asks {
        host_from: Some("host".to_owned()),
        settings: vec!["host".to_owned()],
        ..asks(url, 60)
    };
    let rights = of_source(url);
    assert_eq!((rights.home, rights.sites), (vec![device], vec![]));
}

#[test]
fn a_site_has_one_name() {
    for url in ["https://API.example.com", "https://api.example.com:443/x"] {
        assert_eq!(of_source(url).sites, [asks("api.example.com", 60)]);
    }
}

#[test]
fn a_plugin_without_wishes_has_none() {
    let bare = rights("id = \"a\"\napi = 1\nname = \"A\"\nupdate = \"1h\"\n");
    assert!(bare.is_none());
}

#[test]
fn what_is_new_is_told_apart() {
    let all = rights(MANIFEST);
    assert!(all.beyond(&all).is_none());
    assert_eq!(all.beyond(&Rights::default()), all);
    // The installed version has less, and `new` is all that is told.
    let without = |from: &str, to: &str| {
        assert!(MANIFEST.contains(from), "{from}");
        let before = rights(&MANIFEST.replace(from, to));
        assert!(before.beyond(&all).is_none(), "{from}");
        all.beyond(&before)
    };
    let none = Rights::default;
    let first = Rights {
        sites: all.sites[..1].to_vec(),
        ..none()
    };
    let source = |name: &str| {
        let from = MANIFEST
            .find(&format!("[[sources]]\nname = \"{name}\""))
            .unwrap();
        let end = MANIFEST[from + 1..].find("[[sources]]");
        end.map_or(&MANIFEST[from..], |end| &MANIFEST[from..=from + end])
    };
    for (new, expected) in [
        (
            without(source("port"), ""),
            Rights {
                sites: all.sites[1..].to_vec(),
                ..none()
            },
        ),
        (
            without(source("roof"), ""),
            Rights {
                home: all.home[..1].to_vec(),
                ..none()
            },
        ),
        (
            without(
                "{{city}}?u={{panel.units}}&c={{ city }}",
                "?u={{panel.units}}",
            ),
            first.clone(),
        ),
        (without("u={{panel.units}}", ""), first.clone()),
        (without("l={{panel.language}}", ""), first),
        (
            without("\"calendars\", ", ""),
            Rights {
                uses: vec![Shared::Calendars],
                ..none()
            },
        ),
        (
            without(
                "[[input]]\nkey = \"message\"\ntype = \"text\"\nlabel = \"Message\"",
                "",
            ),
            Rights {
                writes: true,
                ..none()
            },
        ),
        (
            without("script = \"main.js\"", ""),
            Rights {
                script: true,
                ..none()
            },
        ),
        (without("6h", "1d"), none()),
    ] {
        assert_eq!(new, expected);
    }
    // Another address of a device is another device.
    let moved = rights(&MANIFEST.replace("20/rates.json", "20/relay"));
    let new = moved.beyond(&all);
    assert_eq!(new.home, [asks("http://192.168.1.20/relay", 5)]);
    assert_eq!((new.sites, new.uses), (vec![], vec![]));
}

#[test]
fn a_script_that_asks_shows_all_that_it_can_send() {
    let text = r#"
id = "news"
api = 1
name = "News"
update = "1h"
sites = ["api.example.com", "*.example.org"]

[[settings]]
key = "key"
type = "secret"

[[settings]]
key = "feed"
type = "address"

[[sources]]
name = "news"
load = "load.js"
every = "6h"

[[sources]]
name = "more"
load = "load.js"
every = "1h"
"#;
    let of_script = |whom: &str, host_from: Option<&str>| Asks {
        host_from: host_from.map(str::to_owned),
        settings: vec!["key".to_owned(), "feed".to_owned()],
        language: true,
        units: true,
        by_script: true,
        ..asks(whom, 60)
    };
    let expected = Rights {
        sites: vec![
            of_script("api.example.com", None),
            of_script("*.example.org", None),
        ],
        home: vec![of_script("{{feed}}", Some("feed"))],
        uses: Vec::new(),
        writes: false,
        script: true,
    };
    let all = rights(text);
    assert_eq!(all, expected);

    // One more site is a new right, and so is a script where only an address was.
    let fewer = rights(&text.replace(", \"*.example.org\"", ""));
    assert_eq!(all.beyond(&fewer).sites, [of_script("*.example.org", None)]);
    assert!(fewer.beyond(&all).is_none());
}

/// So they stand in the list of plugins, where a card shows them.
#[test]
fn rights_go_through_json() {
    let all = rights(MANIFEST);
    let json = serde_json::to_string(&all).unwrap();
    assert_eq!(serde_json::from_str::<Rights>(&json).unwrap(), all);
    let site = of_source("https://api.example.com/");
    let json = r#"{"sites":[{"whom":"api.example.com","every_minutes":60}]}"#;
    assert_eq!(serde_json::to_string(&site).unwrap(), json);
    assert_eq!(serde_json::to_string(&Rights::default()).unwrap(), "{}");
}

#[test]
fn a_plugin_needs_a_key_if_one_of_its_secrets_is_not_optional() {
    let secret = |key: &str, more: &str| {
        format!("\n[[settings]]\nkey = \"{key}\"\nlabel = \"Key\"\ntype = \"secret\"\n{more}")
    };
    let (needed, optional) = (secret("one", ""), secret("two", "optional = true"));
    let service = "\n[[settings]]\nkey = \"service\"\ntype = \"choice\"\ndefault = \"a\"\n\
                   options = [\"a\", \"b\", \"c\"]\n";
    let some = service.to_owned() + &secret("one", "needs = { service = [\"a\", \"b\"] }");
    let all = some.clone() + &secret("two", "needs = { service = [\"c\"] }");
    let load = "\n[[sources]]\nname = \"rates\"\nload = \"load.js\"\nevery = \"1h\"\n";
    for (secrets, expected) in [
        (String::new(), None),
        (optional.clone(), Some(Key::Optional)),
        (format!("{optional}{needed}"), Some(Key::Needed)),
        // Without a key for `c`, but with one for each of the three.
        (some, Some(Key::Optional)),
        (all, Some(Key::Needed)),
    ] {
        let text = format!(
            "id = \"rates\"\napi = 1\nname = \"Rates\"\nupdate = \"1h\"\n\
             sites = [\"api.example.com\"]\n{secrets}{load}"
        );
        assert_eq!(Key::of(&Manifest::parse(&text).unwrap()), expected);
    }
}

#[test]
fn whoever_gets_the_town_filled_in_knows_the_place() {
    let text = MANIFEST.replacen("default = \"\"", "default = \"\"\nprefill = \"place\"", 1);
    for (uses, expected) in [
        ("", vec![Shared::Place]),
        ("\"place\"", vec![Shared::Place]),
        ("\"weather\"", vec![Shared::Weather]),
    ] {
        let text = text.replace("\"calendars\", \"place\"", uses);
        assert_eq!(rights(&text).uses, expected);
    }
}
