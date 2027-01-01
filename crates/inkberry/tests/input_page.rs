//! What people type into a plugin, on its page: a message and a list of tasks.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::plugins::open_beside;
use inkberry::web::site::Saved;
use inkberry_core::change::Refusal;
use inkberry_core::input::{Entry, Line, Note};
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::Screen;
use jiff::Timestamp;
use serde_json::{Value, json};

use common::{Answer, Call, World, setup};

const SENT: &str = "2026-12-29T06:40:00Z";

/// The board has the program's own Note and Tasks beside the usual plugins, and Weather is always on.
/// Changes and entries are made as the loop makes them.
fn world() -> World {
    let world = World::new(setup());
    world.is_real.store(true, Ordering::SeqCst);
    for id in ["note", "tasks"] {
        install(&world, open_beside(Path::new(""), id).unwrap());
        list(&world, id, id);
    }
    world
}

fn install(world: &World, plugin: inkberry::plugins::Plugin) {
    let mut state = world.state.lock().unwrap();
    let id = plugin.manifest.id.clone();
    let manifest = plugin.manifest.clone();
    state.setup.plugins.insert(id.clone(), manifest);
    Arc::make_mut(&mut state.plugins).insert(id, Arc::new(plugin));
}

fn list(world: &World, id: &str, plugin: &str) {
    let screen = Screen {
        id: id.to_owned(),
        plugin: plugin.to_owned(),
        ..Screen::default()
    };
    let mut state = world.state.lock().unwrap();
    state.setup.settings.screens.push(screen);
}

fn put(world: &World, screen: &str, key: &str, value: Value) {
    let mut state = world.state.lock().unwrap();
    let its = state.states.entry(screen.to_owned()).or_default();
    its.insert(key.to_owned(), value);
}

fn write(world: &World, text: &str) {
    let note = json!({ "text": text, "sent": SENT, "until": null });
    put(world, "note", "message", note);
}

/// Open tasks with the ids 1, 2 …, then done ones with 101, 102 …, the last one done at last.
fn fill(world: &World, open: &[&str], done: &[&str]) {
    let open = open.iter().zip(1..);
    let open = open.map(|(text, id)| json!({ "id": id, "text": text, "done": null }));
    let done = done.iter().zip(1..).map(|(text, id)| {
        let time = format!("2026-12-28T10:{id:02}:00Z");
        json!({ "id": 100 + id, "text": text, "done": time })
    });
    put(world, "tasks", "tasks", open.chain(done).collect());
}

/// The tasks of the board: their texts, and whether they are done.
fn tasks(world: &World) -> Vec<(String, bool)> {
    let state = world.state.lock().unwrap();
    let tasks = state.states.get("tasks").and_then(|its| its.get("tasks"));
    let tasks: Vec<Line> = serde_json::from_value(tasks.unwrap().clone()).unwrap();
    let tasks = tasks.into_iter();
    tasks.map(|its| (its.text, its.done.is_some())).collect()
}

fn open(world: &World) -> Vec<String> {
    let tasks = tasks(world).into_iter().filter(|(_, is_done)| !is_done);
    tasks.map(|(text, _)| text).collect()
}

fn note(world: &World, screen: &str) -> Option<Note> {
    Note::of(world.state.lock().unwrap().states.get(screen)?, "message")
}

fn page(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    slashes(&answer)
}

/// The templates write every slash of a value as a code.
fn slashes(answer: &Answer) -> String {
    answer.text().replace("&#x2f;", "/")
}

fn plain(html: &str) -> String {
    let pairs = [
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#x2f;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let pairs = pairs.into_iter();
    pairs.fold(html.to_owned(), |text, (code, letter)| {
        text.replace(code, letter)
    })
}

/// The words of a page, without its tags.
fn words(html: &str) -> String {
    let html = html.split("<script type=").next().unwrap();
    let parts = html.split('<').map(|part| match part.split_once('>') {
        Some((_, words)) => words,
        None => "",
    });
    plain(&parts.collect::<Vec<_>>().join(""))
}

fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let (_, rest) = html
        .split_once(from)
        .unwrap_or_else(|| panic!("no {from} in {html}"));
    rest.split_once(to)
        .unwrap_or_else(|| panic!("no {to} in {rest}"))
        .0
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    Some(plain(rest.split_once('"')?.0))
}

type Fields = Vec<(String, String)>;

/// What a browser without script would send for the form of the page.
fn sent(html: &str) -> Fields {
    let form = between(html, "id=\"edit\"", "</form>");
    let (start, rest) = form.split_once("<template>").unwrap_or((form, ""));
    let rest = rest.split_once("</template>").map_or("", |(_, rest)| rest);
    let mut fields = Vec::new();
    let mut select = String::new();
    for part in start.split('<').chain(rest.split('<')) {
        let (tag, text) = part.split_once('>').unwrap_or((part, ""));
        let name = attribute(tag, "name").unwrap_or_default();
        let value = attribute(tag, "value").unwrap_or_default();
        let is = |word: &str| tag.split(' ').any(|part| part == word);
        match tag.split(' ').next().unwrap() {
            _ if is("disabled") => {}
            "input" => {
                let is_box = tag.contains("\"radio\"") || tag.contains("\"checkbox\"");
                if !name.is_empty() && (!is_box || is("checked")) {
                    fields.push((name, value));
                }
            }
            "textarea" => fields.push((name, plain(text))),
            "select" => select = name,
            "option" if is("selected") => fields.push((select.clone(), value)),
            _ => {}
        }
    }
    fields
}

fn encoded(fields: &[(String, String)]) -> String {
    let mut text = form_urlencoded::Serializer::new(String::new());
    text.extend_pairs(fields).finish()
}

/// The same fields with others in their places; those that are new come last, like a button.
fn with(fields: &Fields, changes: &[(&str, &str)]) -> Fields {
    let mut fields = fields.clone();
    for (name, value) in changes {
        match fields.iter_mut().find(|(field, _)| field == name) {
            Some(field) => field.1 = value.to_string(),
            None => fields.push((name.to_string(), value.to_string())),
        }
    }
    fields
}

fn without(fields: &Fields, name: &str, value: &str) -> Fields {
    let mut fields = fields.clone();
    fields.retain(|field| (field.0.as_str(), field.1.as_str()) != (name, value));
    fields
}

fn send(world: &World, fields: &Fields) -> Answer {
    world.post("/change", &encoded(fields))
}

/// Sends a form that is right, and gives the page to which that leads.
fn done(world: &World, fields: &Fields) -> String {
    let answer = send(world, fields);
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    page(world, answer.header(LOCATION))
}

/// The addresses of all pictures on a page.
fn pictures(html: &str) -> Vec<String> {
    let images = html.split("<img ").skip(1);
    images
        .map(|image| attribute(&format!(" {image}"), "src").unwrap())
        .collect()
}

fn entry(world: &World) -> Entry {
    let mut entries = world.calls().into_iter().filter_map(|call| match call {
        Call::Enter(_, entry) => Some(entry),
        _ => None,
    });
    entries.next().unwrap()
}

#[test]
fn a_message_is_sent() {
    let world = world();
    let html = page(&world, "/plugins/note");
    let says = "There is no note, so the plugin does not appear. The picture is a sample.";
    assert!(html.contains(says), "{html}");
    assert!(html.contains("<label for=\"text\">What to write</label>"));
    assert!(html.contains("The shorter it is, the larger the letters."));
    assert!(!html.contains("Erase the note"));
    assert!(!html.contains("Show it for 10 minutes"));
    let example = "Soup is in the fridge. Back at eight!";
    assert!(html.contains(&format!("placeholder=\"{example}\"")));
    // Every picture shows the example, in its look.
    let query = "input.text=Soup+is+in+the+fridge";
    let all = pictures(&html);
    assert!(all.len() > 3 && all.iter().all(|its| its.contains(query)));
    // The box that decides whether it takes over stands with the text, and only there.
    let form = between(&html, "id=\"edit\"", "</form>");
    assert_eq!(form.matches("name=\"settings.at_once\"").count(), 1);
    assert!(!form.contains(">Options<"));
    assert!(words(form).contains(
        "Show it as soon as it is sentFor an hour, or until someone presses “Got it” on the \
         frame. Then the schedule goes on."
    ));

    let text = with(&sent(&html), &[("input.text", "Back at <nine>\n& late")]);
    let html = done(&world, &text);
    assert!(html.contains("Sent. The panel is drawing, about 19 seconds."));
    assert!(html.contains(">Sent today at 08:15.<"), "{html}");
    assert!(html.contains(">Back at &lt;nine&gt;\n&amp; late</textarea>"));
    assert_eq!(pictures(&html)[0], "/tiles/note");
    assert!(html.contains("Show it for 10 minutes"));
    let its = note(&world, "note").unwrap();
    assert_eq!(its.text, "Back at <nine>\n& late");
    assert!(its.until.is_some());

    world.now.lock().unwrap().wall = Some("2027-01-02T07:15:00Z".parse().unwrap());
    let html = page(&world, "/plugins/note");
    assert!(html.contains(">Sent on 29 December at 08:15.<"), "{html}");
    let twelve = |is| world.state.lock().unwrap().setup.settings.twelve_hours = is;
    twelve(true);
    let sent_at = page(&world, "/plugins/note");
    let expected = ">Sent on 29 December at 8:15\u{202f}AM.<";
    assert!(sent_at.contains(expected), "{sent_at}");
    twelve(false);

    let erased = with(&sent(&html), &[("input.erase", "on")]);
    assert!(html.contains("name=\"input.erase\""));
    let html = done(&world, &erased);
    assert!(html.contains("Saved. The panel is drawing"), "{html}");
    assert!(html.contains(says));
    assert_eq!(note(&world, "note"), None);
}

/// Chinese has no space between sentences.
#[test]
fn a_sent_message_is_told_in_every_language() {
    let world = world();
    write(&world, "Back at ten");
    for (lang, both) in [("en", "seconds. It"), ("zh-Hans", "秒。它")] {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        let page = words(&page(&world, "/plugins/note/added?saved=draws"));
        assert!(page.contains(both), "{lang}: {page}");
    }
}

#[test]
fn other_changes_do_not_send_the_message_again() {
    let world = world();
    let named = |changes: &[(&str, &str)]| {
        let fields = with(&sent(&page(&world, "/plugins/note")), changes);
        done(&world, &fields);
        let calls = world.calls().into_iter();
        let calls = calls.filter(|call| matches!(call, Call::Change(_) | Call::Enter(..)));
        calls.map(|call| matches!(call, Call::Enter(..))).collect()
    };
    write(&world, "Back at\nnine");
    let is_sent: Vec<bool> = named(&[("name", "Hall")]);
    assert_eq!(is_sent, [false]);
    assert_eq!(note(&world, "note").unwrap().until, None);

    // Another text, the button alone and the box that says that it is to appear at once send it.
    let is_sent: Vec<bool> = named(&[("name", "Kitchen"), ("input.text", "Back at ten")]);
    assert_eq!(is_sent, [false, true]);
    let is_sent: Vec<bool> = named(&[]);
    assert_eq!(is_sent, [true]);
    let off = without(
        &sent(&page(&world, "/plugins/note")),
        "settings.at_once",
        "on",
    );
    done(&world, &off);
    write(&world, "Back at nine");
    world.calls();
    let is_sent: Vec<bool> = named(&[("settings.at_once", "on")]);
    assert_eq!(is_sent, [false, true]);
    assert!(note(&world, "note").unwrap().until.is_some());
}

#[test]
fn a_message_adds_its_plugin() {
    let world = world();
    let html = page(&world, "/plugins/add/note");
    // Another one says so; the first is a message.
    assert!(html.contains("<h1>Add another: “Note”</h1>"));
    world
        .state
        .lock()
        .unwrap()
        .setup
        .settings
        .screens
        .truncate(4);
    let html = page(&world, "/plugins/add/note");
    assert!(html.contains("<h1>Write a note</h1>"), "{html}");
    assert!(html.contains("<button class=\"do main\">Send</button>"));
    let fields = with(&sent(&html), &[("input.text", "Back at nine")]);

    let id = Some("note".to_owned());
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: id,
        draws: Some(false),
    });
    let html = done(&world, &fields);
    assert_eq!(note(&world, "note").unwrap().text, "Back at nine");
    assert!(html.contains("<h1>The note is sent</h1>"), "{html}");
    let says = "The panel is drawing it, about 19 seconds. It stays for an hour, or until someone \
                presses “Got it” on the frame. Then the schedule goes on.";
    assert!(html.contains(says), "{html}");
    assert!(html.contains("<a class=\"do main\" href=\"/\">Open the panel</a>"));
    assert!(!html.contains("name=\"show\""));
    assert!(!html.contains("Saved."), "it is said already");
    assert!(html.contains("After an hour the note leaves the panel"));

    // Without the box it waits for its hours.
    let screens = |change: &dyn Fn(&mut Screen)| {
        change(&mut world.state.lock().unwrap().setup.settings.screens[4]);
    };
    screens(&|its| its.settings = serde_json::from_value(json!({ "at_once": false })).unwrap());
    let html = page(&world, "/plugins/note/added?saved=still");
    assert!(html.contains("<h1>The note is saved</h1>"), "{html}");
    assert!(html.contains("name=\"show\""));
    assert!(!html.contains("After an hour"));
}

#[test]
fn someone_else_has_written() {
    let world = world();
    write(&world, "Soup");
    let fields = with(
        &sent(&page(&world, "/plugins/note")),
        &[("input.text", "<b>&\nme")],
    );
    let theirs = json!({ "text": "Not <i>&", "sent": "2026-12-29T07:00:00Z", "until": null });
    put(&world, "note", "message", theirs);

    let answer = send(&world, &fields);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let html = slashes(&answer);
    let versions = between(&html, "class=\"versions\"", "</div>\n");
    let (theirs, yours) = versions.split_once("Yours").unwrap();
    let line = |text: &str| format!("What to write</dt><dd>{text}</dd>");
    assert!(theirs.contains(&line("Not &lt;i&gt;&amp;")), "{html}");
    assert!(yours.contains(&line("&lt;b&gt;&amp;\nme")), "{html}");
    assert!(html.contains(">&lt;b&gt;&amp;\nme</textarea>"));

    // Sending it again replaces the other.
    done(&world, &sent(&html));
    assert_eq!(note(&world, "note").unwrap().text, "<b>&\nme");
}

#[test]
fn a_list_is_edited() {
    let world = world();
    let html = page(&world, "/plugins/tasks");
    let says = "The list is empty, so the plugin does not appear. The picture is a sample.";
    assert!(html.contains(says), "{html}");
    assert!(html.contains(">The list is empty. Write the first task.<"));
    assert!(pictures(&html)[0].contains("input.new=Buy+light+bulbs"));

    fill(
        &world,
        &["Buy bulbs", "Call <Ann>", "Water", "Books", "Cake"],
        &[],
    );
    let html = page(&world, "/plugins/tasks");
    assert!(html.contains("<h2 id=\"todo\">Things to do</h2>"), "{html}");
    assert!(html.contains("The panel writes the first task large and shows four more with it."));
    assert!(html.contains("aria-label=\"Done: Call &lt;Ann&gt;\""));
    let does = "B ticks off the first task, C moves it to the end of the list.";
    assert!(html.contains(does), "{html}");
    assert_eq!(pictures(&html)[0], "/tiles/tasks");
    // The first cannot go up and the last not down.
    assert!(html.contains("name=\"input.up\" value=\"1\" disabled"));
    assert!(html.contains("name=\"input.down\" value=\"5\" disabled"));
    assert_eq!(html.matches("\" disabled").count(), 2);

    let fields = sent(&html);
    let order = |fields: &Fields| {
        let fields = fields.iter().filter(|(name, _)| name == "input.line");
        fields
            .map(|(_, id)| id.parse().unwrap())
            .collect::<Vec<u64>>()
    };
    assert_eq!(order(&fields), [1, 2, 3, 4, 5]);
    let fields = with(
        &fields,
        &[
            ("input.text.3", "Water the lemon"),
            ("input.done", "2"),
            ("input.new", "Milk\nBread\nCoffee"),
            ("input.down", "4"),
        ],
    );
    let html = done(&world, &fields);
    let expected = [
        "Buy bulbs",
        "Water the lemon",
        "Cake",
        "Books",
        "Milk",
        "Bread",
        "Coffee",
    ];
    assert_eq!(open(&world), expected);
    assert!(html.contains("Done: 1<"), "{html}");
    assert_eq!(order(&sent(&html))[..3], [1, 3, 5]);

    let id = order(&sent(&html))[3].to_string();
    done(&world, &with(&sent(&html), &[("input.delete", &id)]));
    assert!(!open(&world).contains(&"Books".to_owned()));
}

#[test]
fn an_old_page_loses_nothing() {
    let world = world();
    fill(&world, &["Bulbs", "Plumber", "Lemon", "Books"], &[]);
    let mine = sent(&page(&world, "/plugins/tasks"));
    let theirs = mine.clone();
    // The panel ticks one off, and another phone adds one.
    let tick = world.post("/enter", "screen=tasks&line=1&done=on");
    assert_eq!(tick.status, StatusCode::OK);
    done(&world, &with(&theirs, &[("input.new", "Milk")]));
    done(&world, &with(&mine, &[("input.text.3", "Water the lemon")]));
    assert_eq!(
        open(&world),
        ["Plumber", "Water the lemon", "Books", "Milk"]
    );
}

#[test]
fn done_tasks_come_back() {
    let world = world();
    fill(&world, &["Bulbs", "Plumber"], &["Doctor", "Internet"]);
    let html = page(&world, "/plugins/tasks");
    assert!(html.contains("<summary>Done: 2</summary>"), "{html}");
    let finished = between(&html, "class=\"finished\"", "</details>");
    let (newest, _) = finished.split_once("Doctor").unwrap();
    assert!(newest.contains("Internet"));
    assert!(html.contains("Ticking a task off is saved at once."));

    let fields = without(&sent(&html), "input.done", "101");
    done(&world, &fields);
    assert_eq!(open(&world), ["Bulbs", "Plumber", "Doctor"]);
    assert!(page(&world, "/plugins/tasks").contains("Done: 1<"));

    // With 50 open ones there is no room for it.
    let many: Vec<_> = (0..50).map(|_| "Task").collect();
    fill(&world, &many, &["Doctor"]);
    let fields = sent(&page(&world, "/plugins/tasks"));
    let answer = send(&world, &without(&fields, "input.done", "101"));
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let html = slashes(&answer);
    let finished = between(&html, "class=\"finished\"", "</details>");
    assert!(finished.starts_with(" open"), "{finished}");
    assert!(finished.contains("id=\"wrong\""), "{finished}");
}

#[test]
fn mistakes_stand_beside_their_field() {
    let world = world();
    fill(&world, &["Bulbs", "Plumber"], &[]);
    let hours = [("when", "chosen"), ("from", "10:00"), ("to", "11:00")];
    let html = page(&world, "/plugins/tasks");
    let fields = with(&sent(&html), &hours);
    let long = "Long <task> ".repeat(8);
    let many = vec!["Task"; 49].join("\n");
    let too_long = "This is too long. The most is 80 characters.";
    for (name, text, sentence) in [
        ("input.text.2", &*long, too_long),
        ("input.text.2", "🍲 🍲", "Write at least one word."),
        ("input.new", &*long, too_long),
        ("input.new", &*many, "The list has 50 tasks"),
    ] {
        let answer = send(&world, &with(&fields, &[(name, text)]));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
        let html = slashes(&answer);
        // It stands in the row, which has the focus and what was typed.
        let row = between(&html, "id=\"wrong\"", "</p>");
        assert!(plain(row).contains(sentence), "{row}");
        let before = html.split("id=\"wrong\"").next().unwrap();
        let row = &before[before.rfind("<li").unwrap()..];
        assert!(row.contains(&format!("name=\"{name}\"")), "{row}");
        assert!(row.contains(" aria-invalid=\"true\" autofocus"), "{row}");
        assert!(plain(row).contains(text.lines().next().unwrap()), "{row}");
        assert!(html.contains("value=\"10:00\""));
    }
    // An empty field before it does not change which one is meant.
    let mut news = with(&fields, &[("input.new", "Milk")]);
    for text in ["", "🍲"] {
        news.push(("input.new".to_owned(), text.to_owned()));
    }
    let html = slashes(&send(&world, &news));
    let before = html.split("id=\"wrong\"").next().unwrap();
    assert!(before[before.rfind("<li").unwrap()..].contains("🍲"));
    assert!(html.contains("value=\"Milk\""));
    assert_eq!(tasks(&world).len(), 2);

    let html = page(&world, "/plugins/note");
    let fields = with(&sent(&html), &hours);
    let long = "x".repeat(161);
    for (text, sentence) in [
        (&*long, "The most is 160 characters"),
        ("🍲", "Write at least one word"),
        ("", "Write at least one word"),
    ] {
        let html = slashes(&send(&world, &with(&fields, &[("input.text", text)])));
        assert!(html.contains(sentence), "{html}");
        assert!(
            html.contains(&format!("autofocus>{text}</textarea>")),
            "{html}"
        );
        // What cannot be sent cannot be drawn.
        assert!(pictures(&html).iter().all(|its| its.contains("Soup")));
    }

    let text = with(&fields, &[("input.text", "Back at nine")]);
    *world.entered.lock().unwrap() = Err(Refusal::NotSaved(String::new()));
    let html = slashes(&send(&world, &with(&text, &[("when", "always")])));
    assert!(html.contains("The memory card"), "{html}");
    assert!(html.contains(">Back at nine</textarea>"));

    let time = world.now.lock().unwrap().wall.take();
    let html = slashes(&send(&world, &text));
    assert!(
        html.contains("The panel does not know the time yet"),
        "{html}"
    );
    assert!(html.contains(">Back at nine</textarea>"));
    assert!(html.contains("form=\"edit\">Save again"));
    world.now.lock().unwrap().wall = time;
    let settings = &world.state.lock().unwrap().setup.settings;
    assert!(settings.screens.iter().all(|its| its.when.is_none()));
}

#[test]
fn pictures_have_short_addresses() {
    let world = world();
    let text = "Щ".repeat(80);
    fill(&world, &vec![&*text; 50], &["Done"]);
    let html = page(&world, "/plugins/tasks");
    let refused = send(&world, &with(&sent(&html), &[("input.new", "One more")]));
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    write(&world, &"Щ".repeat(160));
    let long = with(
        &sent(&page(&world, "/plugins/note")),
        &[("when", "chosen"), ("from", "x")],
    );
    let long = send(&world, &long);
    for html in [html, slashes(&refused), slashes(&long)] {
        let all = pictures(&html);
        assert!(all.len() > 3);
        for address in all {
            assert!(address.len() < 2048, "{address}");
            assert_eq!(world.get(&address).status, StatusCode::OK, "{address}");
        }
    }
}

#[test]
fn every_plugin_with_an_input_has_a_page() {
    let world = world();
    let mut plugin = open_beside(Path::new(""), "tasks").unwrap();
    let manifest = Manifest::parse(
        r#"
        id = "gifts"
        api = 0
        name = "Gifts"
        script = "main.js"
        update = "1d"
        [[input]]
        key = "wishes"
        type = "list"
        label = "Wishes"
        [[action]]
        id = "bought"
        label = "Bought"
        repeat = false
        "#,
    )
    .unwrap();
    plugin.manifest = Arc::new(manifest);
    plugin.texts = Vec::new();
    install(&world, plugin);
    list(&world, "gifts", "gifts");
    let html = page(&world, "/plugins/gifts");
    assert!(html.contains("<h2 id=\"todo\">Wishes</h2>"), "{html}");
    assert!(html.contains("B: “Bought”."), "{html}");
    done(&world, &with(&sent(&html), &[("input.new", "A kite")]));
    let state = world.state.lock().unwrap();
    assert_eq!(state.states["gifts"]["wishes"][0]["text"], "A kite");
}

/// A plugin that lacks the language of the page says so, for whoever listens to it.
#[test]
fn the_words_of_a_plugin_have_their_language() {
    let world = world();
    let mut plugin = open_beside(Path::new(""), "note").unwrap();
    plugin.texts.retain(|(lang, _)| lang == "en");
    install(&world, plugin);
    let html = page(&world, "/plugins/note");
    assert!(!html.contains("<label for=\"text\" lang="));
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    let html = page(&world, "/plugins/note");
    assert!(html.contains("<label for=\"text\" lang=\"en\">What to write</label>"));
    assert!(html.contains("<span><span lang=\"en\">Show it as soon as it is sent</span><small>"));
}

#[test]
fn a_deleted_plugin_says_what_is_lost() {
    let world = world();
    let question = |id: &str| {
        let html = page(&world, &format!("/plugins/{id}"));
        words(between(&html, "id=\"ask-p\"", "</div>"))
    };
    assert!(!question("note").contains("erased"));
    write(&world, "Soup");
    assert!(question("note").contains("The text of the note is erased. Its look,"));
    fill(&world, &["1", "2", "3"], &["4"]);
    let says = question("tasks");
    assert!(
        says.contains("The list is erased: 3 open tasks and 1 done task. Its look,"),
        "{says}"
    );
    fill(&world, &["1"], &[]);
    assert!(question("tasks").contains("The list is erased: 1 open task. "));
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    fill(&world, &["1", "2", "3", "4", "5"], &["6", "7"]);
    assert!(question("tasks").contains("Список сотрётся: 5 дел и 2 сделанных."));
}

#[test]
fn a_tick_that_fails_has_a_sentence() {
    let world = world();
    fill(&world, &["Bulbs"], &[]);
    let answer = world.post("/enter", "screen=tasks&line=77&done=on");
    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(answer.text(), "This task is no longer on the list.");
    world.calls();
    world.post("/enter", "screen=tasks&line=1&done=on");
    assert_eq!(
        entry(&world),
        Entry::Tick {
            line: 1,
            done: true
        }
    );
}

/// How many bytes of style and script a page has.
fn weight(world: &World, html: &str) -> usize {
    let (head, rest) = html.split_once("<noscript>").unwrap();
    let (_, rest) = rest.split_once("</noscript>").unwrap();
    let links = [(head, "href"), (rest, "src")].into_iter();
    let links = links.flat_map(|(html, name)| {
        let tags = html.split('<').filter_map(move |tag| attribute(tag, name));
        tags.filter(|link| link.ends_with(".css") || link.ends_with(".js"))
    });
    let head = head.split('<').filter_map(|tag| attribute(tag, "src"));
    let sizes = links.chain(head).map(|link| {
        let file = world.get(&link);
        assert_eq!(file.status, StatusCode::OK, "{link}");
        file.body.len()
    });
    sizes.sum()
}

#[test]
fn the_pages_stay_light() {
    let world = world();
    write(&world, "Soup");
    fill(&world, &["Task"; 50], &["Done"; 20]);
    for address in [
        "/plugins/note",
        "/plugins/add/note",
        "/plugins/note/added",
        "/plugins/tasks",
        "/plugins/add/tasks",
    ] {
        let html = page(&world, address);
        let weight = weight(&world, &html);
        assert!(weight > 10_000 && weight <= 46_080, "{address}: {weight}");
        assert!(html.contains("/css/plugin.css"));
        // Each takes what its own input needs.
        assert_eq!(html.contains("/js/tasks.js"), address.ends_with("tasks"));
        assert_eq!(html.contains("/css/note.css"), address.ends_with("note"));
    }
    let its = page(&world, "/plugins/weather");
    assert!(!its.contains("/css/note.css") && !its.contains("tasks.js"));
}

#[test]
fn a_time_is_that_of_the_panel() {
    let world = world();
    write(&world, "Soup");
    world.now.lock().unwrap().wall = Some("2026-12-29T23:30:00Z".parse::<Timestamp>().unwrap());
    assert!(page(&world, "/plugins/note").contains("Sent on 29 December at 07:40."));
}
