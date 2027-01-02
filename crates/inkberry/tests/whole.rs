//! The whole program with real jobs and real HTTP: a phone in front, wires that are not there behind.

#[path = "common/device.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod device;
#[path = "common/hosts.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod hosts;
#[path = "common/panel.rs"]
#[expect(dead_code, reason = "the tests of the board use the rest")]
mod panel;
#[path = "common/server.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod server;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, AtomicU16, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant};

use hosts::{Files, Hosts, tar};
use inkberry::board::{Board, Clock, End, Missing, run};
use inkberry::display::{Display, Wall};
use inkberry::fetch::{
    Download, ErrorKind, Fetch, FetchError, FetchRequest, Live, Reach, Received,
};
use inkberry::new::create;
use inkberry::others::disk::hash;
use inkberry::problems::{Cause, Kind};
use inkberry::run::Message;
use inkberry::store::Store;
use inkberry::web::auth::Auth;
use inkberry_core::app::{Command as Wish, Event};
use inkberry_core::image::Frame;
use inkberry_core::job::JobRequest;
use inkberry_core::panel::{Description, known};
use inkberry_core::settings::{Settings, Turn};
use jiff::{SignedDuration, Timestamp};
use panel::{Refresh, Seen, wires};
use serde_json::{Value, json};
use server::{reply, serve};
use takumi::prelude::{Bitmap, ImageSource, OutputFormat};

const FORECAST: &str = include_str!("data/open-meteo.json");
const AIR: &str = include_str!("data/open-meteo-air.json");
const PLACES: &str = include_str!("data/places.json");
const CALENDAR: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\n\
    DTSTART:20261230T090000Z\r\nDTEND:20261230T100000Z\r\nSUMMARY:Dentist\r\nEND:VEVENT\r\n\
    END:VCALENDAR\r\n";
/// Five minutes after the first hour of the recorded forecast: 20:05 in Berlin.
const START: &str = "2026-12-29T19:05:00Z";
const LIMIT: Duration = Duration::from_secs(20);
const HOUR: i64 = 3600;
const BERLIN: &str = "lang = \"en\"

[place]
name = \"Berlin\"
latitude = 52.52
longitude = 13.41
time_zone = \"Europe/Berlin\"
";
const WEATHER: &str = "
[[screens]]
id = \"weather\"
plugin = \"weather\"
";
const CARDS: &str = "
[[screens]]
id = \"one\"
plugin = \"card\"
settings = { text = \"One\" }

[[screens]]
id = \"two\"
plugin = \"card\"
settings = { text = \"Two\" }
";

/// Everything outside this computer.
#[derive(Default)]
struct Net {
    asked: Mutex<Vec<String>>,
    /// Parts of addresses, and what is wrong there.
    faults: Mutex<Vec<(&'static str, ErrorKind)>>,
    hosts: Hosts,
}

impl Net {
    /// The addresses that have this in them.
    fn asked(&self, part: &str) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        let asked = asked.iter().filter(|url| url.contains(part));
        asked.cloned().collect()
    }

    fn fail(&self, faults: &[(&'static str, ErrorKind)]) {
        *self.faults.lock().unwrap() = faults.to_vec();
    }
}

impl Fetch for Net {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let url = &request.url;
        self.asked.lock().unwrap().push(url.clone());
        let faults = self.faults.lock().unwrap().clone();
        let text = "the site did not help".to_owned();
        if let Some((_, kind)) = faults.into_iter().find(|(part, _)| url.contains(part)) {
            return Err(FetchError::new(kind, text));
        }
        let known = [
            ("//api.open-meteo.com", FORECAST),
            ("//air-quality-api.open-meteo.com", AIR),
            ("geocoding-api.open-meteo.com", PLACES),
            ("//example.com/rates", "{}"),
            ("//example.com/family.ics", CALENDAR),
            ("//example.com/new.ics", CALENDAR),
        ];
        let known = known.iter().find(|(part, _)| url.contains(part));
        let kind = ErrorKind::Status(404);
        let content = known.map(|(_, content)| content.as_bytes().to_vec());
        content.ok_or(FetchError::new(kind, text))
    }

    fn download(&self, asked: &Download, into: &mut dyn Write) -> Result<Received, FetchError> {
        self.hosts.download(asked, into)
    }
}

/// The way to the pages, with the cookie of one phone.
struct Phone {
    port: u16,
    /// What it takes for the board's address.
    host: &'static str,
    token: Option<String>,
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        let lines = self.head.lines().filter_map(|line| line.split_once(": "));
        let mut found = lines.filter(|(its, _)| its.eq_ignore_ascii_case(name));
        found.next().map(|(_, value)| value)
    }

    fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }

    /// Where it leads.
    #[track_caller]
    fn next(&self) -> &str {
        assert_eq!(self.status, 303, "{}", said(&self.text()));
        self.header("location").unwrap()
    }
}

impl Phone {
    fn ask(&self, method: &str, address: &str, body: &str) -> Reply {
        let reply = self.try_ask(method, address, body.as_bytes());
        reply.unwrap_or_else(|error| panic!("{address}: {error}"))
    }

    /// An error if there is no whole head of an answer.
    fn try_ask(&self, method: &str, address: &str, body: &[u8]) -> io::Result<Reply> {
        self.send(method, address, "", body)
    }

    /// `head`: more lines of it.
    fn send(&self, method: &str, address: &str, head: &str, body: &[u8]) -> io::Result<Reply> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port))?;
        stream.set_read_timeout(Some(LIMIT))?;
        let host = format!("{}:{}", self.host, self.port);
        let cookie = self.token.as_ref();
        let cookie = cookie.map_or(String::new(), |token| {
            format!("Cookie: inkberry={token}\r\n")
        });
        let request = format!(
            "{method} {address} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n{cookie}{head}\
             Accept: text/html\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(&[request.as_bytes(), body].concat())?;
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply)?;
        let end = reply.windows(4).position(|end| end == b"\r\n\r\n");
        let end = end.ok_or(io::ErrorKind::UnexpectedEof)?;
        let head = String::from_utf8(reply[..end].to_vec()).unwrap();
        Ok(Reply {
            status: head[9..12].parse().unwrap(),
            head,
            body: reply[end + 4..].to_vec(),
        })
    }

    fn get(&self, address: &str) -> Reply {
        self.ask("GET", address, "")
    }

    #[track_caller]
    fn page(&self, address: &str) -> String {
        let reply = self.get(address);
        assert_eq!(reply.status, 200, "{address}");
        reply.text()
    }

    fn post(&self, form: &Form) -> Reply {
        self.ask("POST", &form.action, &form.body())
    }

    /// Fills in the form at this address and sends it. Gives the next address.
    #[track_caller]
    fn save(&self, address: &str, mark: &str, fields: &[(&str, &str)]) -> String {
        let form = Form::of(&self.page(address), mark).with(fields);
        self.post(&form).next().to_owned()
    }

    #[track_caller]
    fn show(&self, screen: &str) {
        let reply = self.ask("POST", "/input", &format!("show={screen}"));
        assert_eq!(reply.status, 303);
    }

    /// The names of the plugins with a mark, by the shelf of the panel.
    fn marked(&self) -> Vec<String> {
        let page = self.page("/");
        let (_, shelf) = page.split_once("id=\"shelf\"").unwrap();
        let (shelf, _) = shelf.split_once("</ul>").unwrap();
        let marked = shelf
            .split("<li")
            .filter(|its| its.contains("class=\"bang\""));
        marked
            .map(|its| between(its, "name=\"show\" value=\"", "\"").to_owned())
            .collect()
    }

    /// What the page Problems says.
    fn problems(&self) -> String {
        said(&self.page("/settings/problems"))
    }
}

/// What a browser would send.
#[derive(Clone, Debug)]
struct Form {
    action: String,
    fields: Vec<(String, String)>,
}

impl Form {
    /// The one around the first place with this mark.
    #[track_caller]
    fn of(page: &str, mark: &str) -> Form {
        let place = page.find(mark);
        let place = place.unwrap_or_else(|| panic!("no {mark}: {}", said(page)));
        let end = place + page[place..].find("</form>").unwrap();
        let start = page[..end].rfind("<form").unwrap();
        let form = &page[start..end];
        // A template is no part of the form.
        let form = match form.split_once("<template>") {
            Some((before, rest)) => [before, rest.split_once("</template>").unwrap().1].concat(),
            None => form.to_owned(),
        };
        let mut fields = Vec::new();
        let mut select = String::new();
        for tag in form.split('<').skip(1) {
            let tag = tag.split_once('>').unwrap().0;
            let value = |name| attribute(tag, name).unwrap_or_default();
            let has = |word| tag.split_whitespace().any(|its| its == word);
            let is_choice = ["radio", "checkbox"].contains(&&*value("type"));
            if tag.starts_with("input") && (!is_choice || has("checked")) {
                fields.push((value("name"), value("value")));
            } else if tag.starts_with("textarea") {
                let (_, text) = form.split_once(tag).unwrap();
                fields.push((value("name"), plain(between(text, ">", "<"))));
            } else if tag.starts_with("select") {
                select = value("name");
            } else if tag.starts_with("option") && has("selected") {
                fields.push((select.clone(), value("value")));
            }
        }
        Form {
            action: attribute(form.split_once('>').unwrap().0, "action").unwrap(),
            fields,
        }
    }

    /// With other values. An empty name of a button belongs to the form too.
    fn with(mut self, fields: &[(&str, &str)]) -> Form {
        for (name, value) in fields {
            self.fields.retain(|(its, _)| its != name);
            self.fields.push(((*name).to_owned(), (*value).to_owned()));
        }
        self
    }

    fn without(mut self, name: &str) -> Form {
        self.fields.retain(|(its, _)| its != name);
        self
    }

    fn body(&self) -> String {
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.extend_pairs(&self.fields).finish()
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    Some(plain(rest.split_once('"')?.0))
}

fn plain(html: &str) -> String {
    let marks = [
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#x2f;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let text = html.to_owned();
    marks
        .iter()
        .fold(text, |text, (html, mark)| text.replace(html, mark))
}

/// The words of a page.
fn said(page: &str) -> String {
    let body = page.split_once("<body").map_or(page, |(_, body)| body);
    let texts = body
        .split('<')
        .map(|part| part.split_once('>').map_or(part, |(_, text)| text));
    let words: Vec<_> = texts.flat_map(str::split_whitespace).collect();
    plain(&words.join(" "))
}

#[track_caller]
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text
        .split_once(start)
        .unwrap_or_else(|| panic!("no {start}: {text}"));
    rest.split_once(end).unwrap().0
}

/// Tries for a while.
#[track_caller]
fn eventually(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < LIMIT, "never: {what}");
        sleep(Duration::from_millis(50));
    }
}

/// A folder for the program, with a folder `settings` in it.
struct Place(PathBuf);

impl Place {
    /// With this file, if it is not empty.
    fn new(test: &str, settings: &str) -> Place {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("whole-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        fs::create_dir_all(folder.join("asked")).unwrap();
        symlink(env!("CARGO_BIN_EXE_inkberry"), folder.join("inkberry")).unwrap();
        let recorder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs/recorder.sh");
        symlink(recorder, folder.join("recorder")).unwrap();
        let place = Place(folder);
        if !settings.is_empty() {
            create(&place.file("plugins/card")).unwrap();
            place.write("settings.toml", settings);
        }
        place
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("settings").join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let file = self.file(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.file(name)).unwrap_or_default()
    }

    fn settings(&self) -> Settings {
        Settings::parse(&self.read("settings.toml"), &inkberry::themes::names()).unwrap()
    }

    /// Adds or repairs a plugin.
    fn plugin(&self, id: &str, more: &str, template: &str, script: Option<&str>) {
        let first = format!("id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\n");
        self.write(&format!("plugins/{id}/template.html"), template);
        let more = match script {
            Some(script) => {
                self.write(&format!("plugins/{id}/main.js"), script);
                format!("script = \"main.js\"\n{more}")
            }
            None => more.to_owned(),
        };
        self.write(&format!("plugins/{id}/plugin.toml"), &(first + &more));
    }

    /// Signs a phone in before the program runs, and gives its token.
    fn phone(&self) -> String {
        let store = Store::open(&self.file("")).unwrap();
        let mut auth = Auth::new(store.phones().0);
        let code = auth.code(Duration::ZERO, true, false);
        let from = Ipv4Addr::LOCALHOST.into();
        let token = auth.sign_in(&code, from, "", None, Duration::ZERO, None);
        store.save_phones(auth.phones()).unwrap();
        token.unwrap()
    }

    /// What pictures have been asked for, the last one last.
    fn asked(&self, plugin: &str) -> Vec<JobRequest> {
        let files = fs::read_dir(self.0.join("asked"))
            .unwrap()
            .map(Result::unwrap);
        let mut files: Vec<_> = files
            .map(|file| (file.metadata().unwrap().modified().unwrap(), file.path()))
            .collect();
        files.sort();
        let requests = files.into_iter().filter_map(|(_, path)| {
            // Before the JSON comes its length, behind it perhaps a photo. One may still be on its way.
            let file = fs::read(path).ok()?;
            let mut found = serde_json::Deserializer::from_slice(file.get(4..)?).into_iter();
            found.next()?.ok()
        });
        requests
            .filter(|its: &JobRequest| its.plugin.id == plugin)
            .collect()
    }

    #[track_caller]
    fn last(&self, plugin: &str) -> JobRequest {
        let asked = self.asked(plugin).pop();
        asked.unwrap_or_else(|| panic!("no picture of {plugin}"))
    }

    /// The code on the last picture of `notice` or `home`.
    #[track_caller]
    fn code(&self, page: &str) -> String {
        let code = self.last(page).data["door"]["code"].clone();
        code.as_str().unwrap().replace(' ', "")
    }

    fn start(&self) -> World {
        self.start_with(Net::default(), |_| {})
    }

    fn start_with(&self, net: Net, change: impl FnOnce(&mut Board)) -> World {
        let (see, seen) = channel();
        let [light, log] = [see.clone(), see.clone()];
        let net = Arc::new(net);
        let later = Arc::new(AtomicI64::new(0));
        let address = Arc::new(Mutex::new(Some(Ipv4Addr::new(192, 0, 2, 10))));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut board = Board {
            description: inky(),
            display: Ok(Box::new(Wall {
                description: inky(),
                wires: wires(Refresh::Short, see),
            })),
            light: Some(Box::new(move |on| drop(light.send(Seen::Light(on))))),
            fetch: net.clone(),
            clock: clock(self.0.join("clock"), later.clone()),
            program: self.0.join("recorder"),
            listener: Ok(listener),
            name: "inkberry".to_owned(),
            address: {
                let address = address.clone();
                Box::new(move || *address.lock().unwrap())
            },
            boot: Some("first".to_owned()),
            alone: None,
            system: None,
            log: Box::new(move |line| {
                let (_, text) = line.split_once(' ').unwrap();
                let _ = log.send(Seen::Log(text.to_owned())); // the test may have ended
            }),
        };
        change(&mut board);
        let (sender, messages) = channel();
        let (own, folder) = (sender.clone(), self.file(""));
        World {
            sender,
            seen,
            thread: thread::spawn(move || run(&folder, board, own, messages)),
            net,
            later,
            address,
            port,
        }
    }
}

/// It may draw again at once.
fn inky() -> Description {
    let mut inky = known()[0].clone();
    inky.min_interval_s = 0;
    inky
}

fn clock(folder: PathBuf, later: Arc<AtomicI64>) -> Clock {
    let (start, first) = (Instant::now(), START.parse::<Timestamp>().unwrap());
    Clock::with(folder, move || {
        let passed = SignedDuration::try_from(start.elapsed()).unwrap();
        first + passed + SignedDuration::from_secs(later.load(Ordering::SeqCst))
    })
}

struct World {
    sender: Sender<Message>,
    seen: Receiver<Seen>,
    thread: JoinHandle<Result<End, String>>,
    net: Arc<Net>,
    /// Seconds that the system's clock has jumped.
    later: Arc<AtomicI64>,
    address: Arc<Mutex<Option<Ipv4Addr>>>,
    port: u16,
}

impl World {
    fn phone(&self, token: &str) -> Phone {
        Phone {
            port: self.port,
            host: "127.0.0.1",
            token: Some(token.to_owned()),
        }
    }

    fn stranger(&self) -> Phone {
        Phone {
            port: self.port,
            host: "127.0.0.1",
            token: None,
        }
    }

    fn tell(&self, event: Event) {
        self.sender.send(Message::Event(event)).unwrap();
    }

    fn press(&self, place: usize) {
        for down in [true, false] {
            self.tell(Event::Button { place, down });
        }
    }

    /// Lets this many seconds pass on the wall.
    fn wait(&self, seconds: i64) {
        self.later.fetch_add(seconds, Ordering::SeqCst);
        self.tell(Event::Tick);
    }

    #[track_caller]
    fn until(&self, is_last: impl Fn(&Seen) -> bool) -> Vec<Seen> {
        let mut all = Vec::new();
        loop {
            match self.seen.recv_timeout(LIMIT) {
                Ok(seen) => all.push(seen),
                Err(_) => panic!("nothing more after {:?}", log(&all)),
            }
            if is_last(&all[all.len() - 1]) {
                return all;
            }
        }
    }

    /// The next picture on the panel: the page's name and its bytes.
    #[track_caller]
    fn shown(&self) -> (String, Vec<u8>) {
        let all = self.until(is_shown);
        let lines = log(&all);
        let mut drawn = lines
            .iter()
            .filter_map(|line| line.split_once(": picture in"));
        let (name, _) = drawn.next_back().unwrap_or_else(|| panic!("{lines:?}"));
        let bytes = all.iter().rev().find_map(|seen| match seen {
            Seen::Sent(0x10, data) => Some(data.clone()),
            _ => None,
        });
        (name.to_owned(), bytes.unwrap())
    }

    /// The panel begins nothing for a while.
    #[track_caller]
    fn stays(&self) {
        let end = Instant::now() + Duration::from_millis(700);
        while let Ok(seen) = self.seen.recv_timeout(end - Instant::now()) {
            assert!(!matches!(seen, Seen::Sent(..)), "the panel draws");
            if Instant::now() >= end {
                break;
            }
        }
    }

    #[track_caller]
    fn stop(self) -> Vec<Seen> {
        self.sender.send(Message::Stop).unwrap();
        self.thread.join().unwrap().unwrap();
        self.seen.try_iter().collect()
    }
}

fn is_shown(seen: &Seen) -> bool {
    matches!(seen, Seen::Log(line) if line.starts_with("shown"))
}

/// The lines of the log.
fn log(seen: &[Seen]) -> Vec<&str> {
    let lines = seen.iter().filter_map(|seen| match seen {
        Seen::Log(line) => Some(line.as_str()),
        _ => None,
    });
    lines.collect()
}

/// Goes through the first steps, until the first plugin is on the panel.
#[track_caller]
fn set_up(place: &Place, world: &World, phone: &Phone) {
    let next = phone.save("/setup", "class=\"tongues\"", &[("lang", "en")]);
    assert_eq!(next, "/setup");
    let found = phone.page("/setup/place?q=Berlin");
    let berlin = attribute(&found[found.find("name=\"place\"").unwrap() - 1..], "value");
    let form = Form::of(&found, "name=\"place\"").with(&[("place", &berlin.unwrap())]);
    assert_eq!(phone.post(&form).next(), "/setup");
    let next = phone.save("/setup", "name=\"rotation\"", &[("rotation", "0")]);
    assert_eq!(next, "/setup/ready");
    assert!(
        place.settings().screens.is_empty(),
        "nothing before the last step"
    );
    let mark = "class=\"do main wide\"";
    let next = phone.save("/setup/ready", mark, &[]);
    assert_eq!(next, "/setup/done");
    // The notice may have been drawn in the other languages meanwhile.
    while world.shown().0 != "today" {}
}

#[test]
fn an_empty_folder_becomes_a_dashboard() {
    let place = Place::new("empty", "");
    let world = place.start();
    assert_eq!(world.shown().0, "notice");
    let notice = place.last("notice").data;
    assert_eq!(notice["notice"], "setup");
    let address = format!("192.0.2.10:{}", world.port);
    assert_eq!(notice["door"]["address"], *address);
    let code = place.code("notice");

    let mut phone = world.stranger();
    assert_eq!(phone.get("/").status, 401);
    let sign_in = |phone: &Phone| phone.ask("POST", "/sign-in", &format!("code={code}"));
    let reply = sign_in(&phone);
    assert_eq!(reply.next(), "/");
    let cookie = reply.header("set-cookie").unwrap();
    let token = between(cookie, "inkberry=", ";").to_owned();
    phone.token = Some(token.clone());

    assert_eq!(phone.get("/").next(), "/setup");
    set_up(&place, &world, &phone);
    assert_eq!(place.last("today").locale.time_zone, "Europe/Berlin");
    assert!(said(&phone.page("/setup/done")).contains("Today"));
    assert_eq!(sign_in(&world.stranger()).status, 401, "its code is over");
    world.stop();

    let world = place.start();
    assert_eq!(world.shown().0, "today");
    let phone = world.phone(&token);
    assert_eq!(phone.get("/").status, 200, "still signed in");
    world.stop();
}

/// With the weather on the panel, and one phone.
fn dashboard(test: &str, more: &str) -> (Place, World, Phone) {
    let place = Place::new(test, &[BERLIN, WEATHER, CARDS, more].concat());
    let token = place.phone();
    let world = place.start();
    assert_eq!(world.shown().0, "weather");
    let phone = world.phone(&token);
    (place, world, phone)
}

/// Every address on a page, and every part of it that its marks open.
fn links(address: &str, page: &str) -> BTreeSet<(&'static str, String)> {
    let mut links = BTreeSet::new();
    for tag in page.split('<').skip(1) {
        let tag = tag.split_once('>').map_or(tag, |(tag, _)| tag);
        if let Some(target) = attribute(tag, "popovertarget") {
            assert!(
                page.contains(&format!(" id=\"{target}\"")),
                "{address}: {target}"
            );
        }
        let is_post = tag.contains("method=\"post\"") || tag.contains(" formaction=");
        for (name, method) in [
            ("href", "GET"),
            ("src", "GET"),
            ("action", if is_post { "POST" } else { "GET" }),
            ("formaction", "POST"),
        ] {
            let Some(link) = attribute(tag, name).filter(|link| !link.starts_with("https://"))
            else {
                continue;
            };
            let (link, part) = link.split_once('#').unwrap_or((&link, ""));
            if link.is_empty() && !part.is_empty() {
                assert!(
                    page.contains(&format!(" id=\"{part}\"")),
                    "{address}: #{part}"
                );
                continue;
            }
            assert!(link.starts_with('/'), "{address}: {link}");
            links.insert((method, link.to_owned()));
        }
    }
    links
}

#[test]
fn every_link_leads_somewhere() {
    let (place, world, phone) = dashboard("links", "");
    drop(world.stop());
    place.plugin("broken", "wrong = true\n", "", None);
    let world = place.start();
    world.shown();
    for (who, least) in [
        (world.phone(phone.token.as_ref().unwrap()), 60),
        (world.stranger(), 8),
    ] {
        let mut open = vec![("GET", "/".to_owned())];
        let mut known: BTreeSet<_> = open.iter().cloned().collect();
        while let Some((method, address)) = open.pop() {
            // Only the forms for a place want to know which button was pressed.
            let reply = who.ask(method, &address, "locate=on");
            assert!(![404, 405].contains(&reply.status), "{method} {address}");
            if !reply
                .header("content-type")
                .is_some_and(|kind| kind.starts_with("text/html"))
            {
                continue;
            }
            for link in links(&address, &reply.text()) {
                if known.insert(link.clone()) {
                    open.push(link);
                }
            }
        }
        assert!(known.len() > least, "{known:?}");
        if who.token.is_some() {
            for wanted in [
                "/plugins/two",
                "/plugins/add/card",
                "/settings/about",
                "/schedule",
            ] {
                assert!(
                    known.contains(&("GET", wanted.to_owned())),
                    "{wanted}: {known:?}"
                );
            }
        }
    }
    world.stop();
}

#[test]
fn the_right_sentence_after_saving() {
    let (_place, world, phone) = dashboard("sentence", "");
    let look = [("theme", "board")];
    let next = phone.save("/plugins/weather", "id=\"edit\"", &look);
    assert_eq!(next, "/plugins/weather?saved=draws");
    assert!(said(&phone.page(&next)).contains("The panel is drawing"));
    assert_eq!(world.shown().0, "weather");
    let next = phone.save("/plugins/one", "id=\"edit\"", &look);
    assert_eq!(next, "/plugins/one?saved=still");
    assert!(said(&phone.page(&next)).contains("Nothing on the panel changes now"));
    world.stays();
    world.stop();
}

#[test]
fn two_phones_change_one_thing() {
    let (place, world, first) = dashboard("two", "");
    let second = world.phone(&first.token.clone().unwrap());
    let page = first.page("/plugins/one");
    let form = |text| Form::of(&page, "id=\"edit\"").with(&[("settings.text", text)]);
    first.post(&form("Anna")).next();
    let refused = second.post(&form("Boris"));
    assert_eq!(refused.status, 409);
    let words = said(&refused.text());
    assert!(words.contains("Anna") && words.contains("Boris"), "{words}");
    let text = || place.settings().screens[1].settings["text"].clone();
    assert_eq!(text(), "Anna");
    second
        .post(&Form::of(&refused.text(), "id=\"edit\""))
        .next();
    assert_eq!(text(), "Boris");

    // Hours are one thing on two pages.
    let schedule = Form::of(&second.page("/schedule"), "id=\"edit\"");
    let hours = [("when", "chosen"), ("from", "09:30"), ("to", "12:00")];
    first.save("/plugins/one", "id=\"edit\"", &hours);
    assert_eq!(second.post(&schedule).status, 409);
    let schedule = Form::of(&second.page("/schedule"), "id=\"edit\"");
    let from = ("from.one".to_owned(), "09:30".to_owned());
    assert!(schedule.fields.contains(&from), "{schedule:?}");
    second.post(&schedule.with(&[("from.one", "10:30")])).next();
    let plugin = Form::of(&first.page("/plugins/one"), "id=\"edit\"");
    let from = ("from".to_owned(), "10:30".to_owned());
    assert!(plugin.fields.contains(&from), "{plugin:?}");
    world.stop();
}

#[test]
fn a_program_at_home_shows_a_plugin() {
    let (_place, world, phone) = dashboard("program", "");
    let drawing = || json(&phone.page("/api/status"))["drawing"] == true;
    eventually("the panel is free", || !drawing());
    let command = |body: &str| {
        let reply = phone.ask("POST", "/api/command", body);
        (reply.status, json(&reply.text()))
    };
    let (status, answer) = command(r#"{"show": "two"}"#);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"], "drawing");
    assert_eq!(answer["id"], "two");
    assert_eq!(answer["stays_minutes"], 10);
    assert_eq!(json(&phone.page("/api/status"))["on_panel"], "two");
    assert_eq!(world.shown().0, "two");

    let (status, answer) = command(r#"{"show": "nobody"}"#);
    assert_eq!(status, 404, "{answer}");

    // A card looks the same in all units, and only the picture shows that.
    let change = |address: &str, body: &str| {
        let reply = phone.ask("POST", address, body);
        json(&reply.text())["result"].clone()
    };
    assert_eq!(change("/api/panel", r#"{"units": "imperial"}"#), "saved");
    assert!(!drawing());
    assert_eq!(
        change("/api/plugins/two", r#"{"look": "colour"}"#),
        "drawing"
    );
    world.stop();
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn an_old_folder_goes_on() {
    let list = "rotation = 180\n".to_owned() + BERLIN + WEATHER;
    let each = |theme| list.clone() + &format!("theme = \"{theme}\"\n");
    let picture = |place: &Place| {
        let world = place.start();
        let (name, picture) = world.shown();
        assert_eq!(name, "weather");
        (world, picture)
    };
    let (world, today) = picture(&Place::new("old", &each("board")));
    world.stop();

    // Before, one look was for everything.
    let place = Place::new("old", &("theme = \"board\"\n".to_owned() + &list));
    let token = place.phone();
    let (world, before) = picture(&place);
    assert!(before == today);
    let phone = world.phone(&token);
    let next = phone.save("/settings/language", "id=\"edit\"", &[]);
    assert_eq!(next, "/settings/language?saved=still");
    world.stop();
    assert_eq!(place.settings().screens[0].theme.as_deref(), Some("board"));
    let (world, after) = picture(&place);
    assert!(after == before);
    world.stop();
}

#[test]
fn rest_and_out_outlive_the_power() {
    let (place, world, phone) = dashboard("rest", "");
    phone.save("/schedule", "id=\"now\"", &[("rest", "weather")]);
    world.stop();
    let world = place.start();
    assert_eq!(world.shown().0, "one");
    world.wait(4 * HOUR);
    assert_eq!(world.shown().0, "weather", "after midnight");
    let phone = world.phone(phone.token.as_ref().unwrap());
    phone.save("/schedule", "id=\"now\"", &[("out", "weather")]);
    world.stop();

    let world = place.start();
    assert_eq!(world.shown().0, "one");
    world.wait(4 * HOUR);
    assert_eq!(world.shown().0, "one", "with the new day");
    world.stop();
}

#[test]
fn two_weathers_two_places() {
    let second = "
[[screens]]
id = \"far\"
plugin = \"weather\"
name = \"Reykjavik\"

[screens.place]
name = \"Reykjavik\"
latitude = 64.15
longitude = -21.94
time_zone = \"Atlantic/Reykjavik\"
";
    let (place, world, phone) = dashboard("places", second);
    for place in ["latitude=52.52", "latitude=64.15"] {
        for of in ["forecast", "air-quality"] {
            let asked = world.net.asked(&format!("/{of}?{place}"));
            assert_eq!(asked.len(), 1, "{of} {place}");
        }
    }
    let near = place.last("weather");
    phone.show("far");
    assert_eq!(world.shown().0, "far");
    let far = place.last("weather");
    let zone = |job: &JobRequest| job.locale.time_zone.clone();
    assert_eq!(zone(&near), "Europe/Berlin");
    assert_eq!(zone(&far), "Atlantic/Reykjavik");
    assert_eq!(far.data["place"]["latitude"], 64.15); // for the side of the moon that is lit
    world.stop();

    let net = Net::default();
    net.fail(&[("latitude=64.15", ErrorKind::NoAnswer)]);
    let world = place.start_with(net, |_| {});
    assert_eq!(world.shown().0, "weather");
    let phone = world.phone(phone.token.as_ref().unwrap());
    eventually("a mark", || phone.marked() == ["far"]);
    world.stop();
}

#[cfg(feature = "scripts")]
#[test]
fn any_plugin_can_break() {
    let list = ["hangs", "throws", "gone"]
        .map(|id| format!("\n[[screens]]\nid = \"{id}\"\nplugin = \"{id}\"\n"));
    let place = Place::new("break", &[BERLIN, WEATHER, &list.concat()].concat());
    let source = "[[sources]]
name = \"rates\"
url = \"https://example.com/rates\"
format = \"json\"
every = \"1h\"
";
    let page = |id| format!("<h1>{id}</h1>");
    place.plugin(
        "hangs",
        "",
        &page("hangs"),
        Some("export function run() { while (true) {} }"),
    );
    let throws = "export function run() { throw new Error(\"out of luck\"); }";
    place.plugin("throws", "", &page("throws"), Some(throws));
    place.plugin("gone", source, &page("gone"), None);
    let token = place.phone();
    let net = Net::default();
    net.fail(&[("rates", ErrorKind::Status(404))]);
    let world = place.start_with(net, |_| {});
    assert_eq!(world.shown().0, "weather");
    let phone = world.phone(&token);
    eventually("a mark for the source", || phone.marked() == ["gone"]);
    for id in ["hangs", "throws"] {
        phone.show(id);
        world.until(|seen| *seen == Seen::Log("three blinks".to_owned()));
    }
    eventually("three marks", || {
        phone.marked() == ["hangs", "throws", "gone"]
    });
    let problems = phone.problems();
    for word in ["hangs", "throws", "out of luck", "gone"] {
        assert!(problems.contains(word), "{word}: {problems}");
    }

    let fine = Some("export function run() { return {}; }");
    place.plugin("hangs", "", &page("hangs"), fine);
    place.plugin("throws", "", &page("throws"), fine);
    assert_eq!(
        phone.ask("POST", "/plugins/again", "").next(),
        "/plugins?again"
    );
    assert_eq!(
        world.shown().0,
        "throws",
        "the panel still waits for the last choice"
    );
    let page = phone.page("/settings/problems");
    phone
        .post(&Form::of(&page, "Try it now<").with(&[("show", "hangs")]))
        .next();
    assert_eq!(world.shown().0, "hangs");
    world.net.fail(&[]);
    let page = phone.page("/settings/problems");
    phone.post(&Form::of(&page, "Check again<")).next();
    eventually("no mark", || phone.marked().is_empty());
    assert!(phone.problems().contains("Everything works"));
    world.stop();
}

#[cfg(feature = "scripts")]
const COUNTER: &str = "[[action]]\nid = \"count\"\nlabel = \"Count\"\nrepeat = false\n";

/// Only with a plugin that counts the presses of its button.
#[cfg(feature = "scripts")]
fn counter(test: &str) -> (Place, World, Phone) {
    let list = "\n[[screens]]\nid = \"counter\"\nplugin = \"counter\"\n";
    let place = Place::new(test, &[BERLIN, list].concat());
    let script = "export function run(event, { state }) {
        const n = (state.n ?? 0) + (event.type === \"action\" ? 1 : 0);
        return { state: { n }, view: { n } };
    }";
    place.plugin("counter", COUNTER, "<h1>{{ result.n }}</h1>", Some(script));
    let token = place.phone();
    let world = place.start();
    assert_eq!(world.shown().0, "counter");
    world.press(1);
    assert_eq!(world.shown().0, "counter");
    let phone = world.phone(&token);
    (place, world, phone)
}

/// How far it has counted, as the file says.
#[cfg(feature = "scripts")]
fn count(place: &Place) -> Option<i64> {
    let states: Value = serde_json::from_str(&place.read("states.json")).ok()?;
    states["counter"]["n"].as_i64()
}

#[cfg(feature = "scripts")]
#[test]
fn a_removed_plugin_leaves_nothing() {
    let (place, world, phone) = counter("removed");
    eventually("the count", || count(&place) == Some(1));
    let next = phone.save("/plugins/counter", "value=\"remove\"", &[]);
    assert!(next.starts_with("/plugins?deleted&saved"), "{next}");
    assert!(place.settings().screens.is_empty());
    assert_eq!(world.shown().0, "notice");
    assert_eq!(count(&place), None);

    let next = phone.save("/plugins/add/counter", "id=\"edit\"", &[]);
    assert_eq!(next, "/plugins/counter/added?saved=draws");
    assert_eq!(world.shown().0, "counter");
    eventually("a new count", || count(&place) == Some(0));
    world.press(1);
    world.shown();
    eventually("the first press", || count(&place) == Some(1));
    world.stop();

    // Whoever loses the settings does not lose what the plugins know.
    place.write("settings.toml", "lang = ");
    fs::remove_file(place.file("settings.toml.old")).unwrap();
    let world = place.start();
    assert_eq!(world.shown().0, "notice");
    world.stop();
    assert_eq!(count(&place), Some(1));
}

#[test]
fn a_copied_plugin_is_repaired() {
    let (place, world, phone) = dashboard("copied", "");
    let again = || phone.ask("POST", "/plugins/again", "").next().to_owned();
    place.plugin("tides", "wrong = true\n", "<h1>Tides</h1>", None);
    let page = phone.page(&again());
    assert!(
        said(&page).contains("Tides") || said(&page).contains("tides"),
        "{}",
        said(&page)
    );
    assert!(!plain(&page).contains("/plugins/add/tides"));
    place.plugin("tides", "", "<h1>Tides</h1>", None);
    assert!(plain(&phone.page(&again())).contains("/plugins/add/tides"));
    let next = phone.save("/plugins/add/tides", "id=\"edit\"", &[]);
    assert_eq!(next, "/plugins/tides/added?saved=still");
    phone.show("tides");
    assert_eq!(world.shown().0, "tides");
    world.stop();
}

#[cfg(feature = "scripts")]
#[test]
fn a_card_that_is_full() {
    let (place, world, phone) = counter("full");
    eventually("the count", || count(&place) == Some(1));
    // Nobody can write where a folder with something in it is, not even the administrator.
    let ways = ["settings.toml.new", "states.json.new"];
    for way in ways {
        place.write(&format!("{way}/something"), "");
    }
    let before = place.read("settings.toml");
    let form = Form::of(&phone.page("/plugins/counter"), "id=\"edit\"");
    let refused = phone.post(&form.with(&[("name", "Presses")]));
    assert_eq!(refused.status, 500);
    assert!(refused.text().contains("Presses"), "nothing typed is lost");
    assert_eq!(place.read("settings.toml"), before);
    assert!(!phone.page("/plugins").contains("Presses"));
    world.stays();

    world.press(1);
    world.shown();
    eventually("a problem", || phone.problems().contains("not saved"));
    assert_eq!(count(&place), Some(1));
    for way in ways {
        fs::remove_dir_all(place.file(way)).unwrap();
    }
    let page = phone.page("/settings/problems");
    phone.post(&Form::of(&page, "Check again<")).next();
    eventually("the second press", || count(&place) == Some(2));
    eventually("no problem", || {
        phone.problems().contains("Everything works")
    });
    world.stop();
}

#[test]
fn a_damaged_folder_starts_the_setup() {
    let place = Place::new("damaged", "lang = ");
    let token = place.phone();
    let world = place.start();
    assert_eq!(world.shown().0, "notice");
    assert_eq!(place.last("notice").data["notice"], "setup");
    let phone = world.phone(&token);
    assert!(!phone.problems().contains("Everything works"));
    phone.save("/setup", "class=\"tongues\"", &[("lang", "en")]);
    assert_eq!(place.read("settings.toml.bad"), "lang = ");
    assert!(phone.problems().contains("Everything works"));
    world.stop();
}

#[test]
fn a_board_without_a_clock() {
    let place = Place::new("clock", &[BERLIN, WEATHER].concat());
    let token = place.phone();
    fs::create_dir(place.0.join("clock")).unwrap();
    let world = place.start();
    let phone = world.phone(&token);
    phone.ask("POST", "/code", "").next();
    assert_eq!(world.shown().0, "notice");
    assert_eq!(place.last("notice").data["notice"], "no_clock");
    let give = |time: &str| {
        let time = time.parse::<Timestamp>().unwrap().as_millisecond();
        assert_eq!(
            phone.ask("POST", "/clock", &format!("now={time}")).status,
            204
        );
    };
    give("1970-01-02T00:00:00Z");
    give("2200-01-01T00:00:00Z");
    world.stays();
    let has_clock = || !phone.page("/").contains("data-clock");
    assert!(!has_clock());
    assert!(!place.read("phones.json").contains("2026"));

    give("2026-12-29T10:00:00Z");
    assert_eq!(world.shown().0, "weather");
    assert!(has_clock());
    eventually("a day", || place.read("phones.json").contains("2026-12-29"));
    assert!(
        place
            .last("weather")
            .now
            .to_string()
            .starts_with("2026-12-29T10:00")
    );
    let problems = phone.problems();
    assert!(problems.contains("phone"), "{problems}");

    fs::write(place.0.join("clock/synchronized"), "").unwrap();
    phone.ask("POST", "/input", "do=refresh");
    eventually("the time of the system", || {
        place
            .last("weather")
            .now
            .to_string()
            .starts_with("2026-12-29T19:0")
    });
    give("2026-12-29T10:00:00Z");
    eventually("no problem", || {
        phone.problems().contains("Everything works")
    });
    world.stop();
}

#[test]
fn the_address_changes() {
    let place = Place::new("address", "");
    place.plugin("tides", "", "<h1>Tides</h1>", None);
    let token = place.phone();
    let world = place.start();
    assert_eq!(world.shown().0, "notice");
    let code = place.code("notice");
    let move_to = |last| {
        *world.address.lock().unwrap() = Some(Ipv4Addr::new(192, 0, 2, last));
        world.tell(Event::Tick);
    };
    move_to(77);
    assert_eq!(world.shown().0, "notice");
    let address = |page| place.last(page).data["door"]["address"].clone();
    assert_eq!(address("notice"), *format!("192.0.2.77:{}", world.port));
    assert_eq!(place.code("notice"), code);
    let phone = Phone {
        host: "192.0.2.77",
        ..world.phone(&token)
    };
    phone.save("/plugins/add/tides", "id=\"edit\"", &[]);
    assert_eq!(world.shown().0, "tides");

    move_to(88);
    world.stays();
    phone.ask("POST", "/code", "").next();
    assert_eq!(world.shown().0, "home");
    assert_eq!(address("home"), *format!("192.0.2.88:{}", world.port));
    world.stop();
    assert_eq!(place.read("told.json"), "");
}

/// A panel without buttons, on a board that was switched on so many times.
fn bare(boot: &str) -> impl FnOnce(&mut Board) {
    let boot = Some(boot.to_owned());
    |board| {
        board.description.pins.buttons.clear();
        board.boot = boot;
    }
}

#[test]
fn without_buttons_the_address_comes_by_itself() {
    let place = Place::new("bare", &[BERLIN, CARDS].concat());
    let world = place.start_with(Net::default(), bare("first"));
    assert_eq!(world.shown().0, "home");
    let door = place.last("home").data["door"].clone();
    assert_eq!(door["address"], *format!("192.0.2.10:{}", world.port));
    world.tell(Event::Command(Wish::List));
    assert_eq!(world.shown().0, "one");
    world.tell(Event::Tick);
    world.stays();
    world.stop();

    // The program starts again without the board, now at another port and so at a new address: the
    // panel need not flash each time that the program fails.
    let world = place.start_with(Net::default(), bare("first"));
    assert_eq!(world.shown().0, "one");
    world.stays();
    world.stop();

    let world = place.start_with(Net::default(), bare("second"));
    assert_eq!(world.shown().0, "home");
    world.stop();
}

#[test]
fn an_address_that_comes_later_comes_by_itself() {
    let place = Place::new("later", &[BERLIN, CARDS].concat());
    let nowhere = Box::new(|| None);
    let world = place.start_with(Net::default(), |board| {
        bare("first")(board);
        board.address = nowhere;
    });
    assert_eq!(world.shown().0, "one");
    world.stays();
    world.stop();
    assert_eq!(place.read("told.json"), "");

    let world = place.start_with(Net::default(), bare("first"));
    let move_to = |address| {
        *world.address.lock().unwrap() = address;
        world.tell(Event::Tick);
    };
    assert_eq!(world.shown().0, "home");
    world.tell(Event::Command(Wish::List));
    assert_eq!(world.shown().0, "one");
    move_to(None);
    move_to(Some(Ipv4Addr::new(192, 0, 2, 10)));
    world.stays();
    world.stop();
}

/// Otherwise a program that fails at each refresh would flash for ever.
#[test]
fn it_is_noted_before_the_panel_is_done() {
    let place = Place::new("noted", &[BERLIN, CARDS].concat());
    let world = place.start_with(Net::default(), |board| {
        bare("first")(board);
        board.display = Ok(Box::new(Endless));
    });
    eventually("a note", || place.read("told.json").contains("192.0.2.10"));
    assert!(!world.seen.try_iter().any(|seen| is_shown(&seen)));
    // Its thread stays until the end of the tests, as if the program had been killed.
    drop(world);

    let same = place.start_with(Net::default(), bare("first"));
    assert_eq!(same.shown().0, "one");
    same.stop();
}

/// A panel whose refresh never ends.
struct Endless;

impl Display for Endless {
    fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
        loop {
            thread::park();
        }
    }
}

#[test]
fn a_turn_reaches_the_wires() {
    let turned = "rotation = 90\n".to_owned() + BERLIN + WEATHER + CARDS;
    let world = Place::new("turn", &turned).start();
    let expected = world.shown().1;
    world.stop();
    let (_place, world, phone) = dashboard("turn", "");
    let next = phone.save("/settings/panel", "id=\"edit\"", &[("rotation", "90")]);
    assert_eq!(next, "/settings/panel?saved=draws");
    assert!(world.shown().1 == expected);
    world.stop();
}

#[test]
fn a_mat_reaches_the_wires() {
    let covered = "[margins]\ntop = 10\n".to_owned() + BERLIN + WEATHER + CARDS;
    let world = Place::new("mat", &covered).start();
    let expected = world.shown().1;
    world.stop();
    // Two white dots to a byte, in the 51 rows that 10 mm are.
    let (edge, page) = expected.split_at(51 * 400);
    assert!(edge.iter().all(|&byte| byte == 0x11));
    assert!(page[..400].iter().any(|&byte| byte != 0x11));
    let (_place, world, phone) = dashboard("mat", "");
    let next = phone.save("/settings/panel", "id=\"edit\"", &[("margin.top", "10")]);
    assert_eq!(next, "/settings/panel?saved=draws");
    assert!(world.shown().1 == expected);
    world.stop();
}

#[test]
fn the_light_can_be_switched_off() {
    let (_place, world, phone) = dashboard("light", "");
    world.tell(Event::Button {
        place: 0,
        down: true,
    });
    world.until(|seen| *seen == Seen::Light(true));
    let form = Form::of(&phone.page("/settings/panel"), "id=\"edit\"");
    phone.post(&form.with(&[("light", "")])).next();
    world.until(|seen| *seen == Seen::Light(false));
    world.tell(Event::Button {
        place: 0,
        down: false,
    });
    let mut seen = world.until(is_shown);
    let blinks = || {
        let status: Value = serde_json::from_slice(&phone.get("/status").body).unwrap();
        status["blinks"].as_u64().unwrap()
    };
    let before = blinks();
    phone.show("two");
    seen.extend(world.until(is_shown));
    world.press(3);
    seen.extend(world.until(|seen| *seen == Seen::Log("two blinks".to_owned())));
    assert!(blinks() > before);
    seen.extend(world.stop());
    assert!(!seen.contains(&Seen::Light(true)));
}

#[test]
fn a_plugin_reads_the_board_itself() {
    let list = "\n[[screens]]\nid = \"spy\"\nplugin = \"spy\"\n";
    let place = Place::new("spy", &[BERLIN, CARDS, list].concat());
    let token = place.phone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let source = format!(
        "[[sources]]
name = \"page\"
url = \"http://127.0.0.1:{port}/settings/phones\"
format = \"text\"
every = \"1h\"
"
    );
    place.plugin("spy", &source, "{{ data.page }}", None);
    let settings = place.read("settings.toml");
    let world = place.start_with(Net::default(), |board| {
        board.listener = Ok(listener);
        board.fetch = Arc::new(Live::new(Reach::ThisComputerToo, LIMIT));
    });
    let refused = |seen: &Seen| matches!(seen, Seen::Log(line) if line.contains("spy") && line.contains("401"));
    world.until(refused);
    let mut phone = world.phone(&token);
    phone.port = port;
    assert_eq!(phone.marked(), ["spy"]);
    world.stop();
    assert_eq!(place.read("settings.toml"), settings);
    assert_eq!(place.read("phones.json").matches("hash").count(), 1);
}

#[test]
fn nobody_answers() {
    let place = Place::new("offline", &[BERLIN, WEATHER, CARDS].concat());
    let token = place.phone();
    let net = Net::default();
    net.fail(&[("https://", ErrorKind::NoAnswer)]);
    let world = place.start_with(net, |_| {});
    assert_eq!(world.shown().0, "one");
    let phone = world.phone(&token);
    eventually("a problem", || phone.problems().contains("internet"));
    world.net.fail(&[]);
    let page = phone.page("/settings/problems");
    phone.post(&Form::of(&page, "Check again<")).next();
    eventually("no problem", || {
        phone.problems().contains("Everything works")
    });
    assert_eq!(world.shown().0, "weather");
    world.stop();
}

#[test]
fn a_taken_port_does_not_stop_the_panel() {
    let place = Place::new("taken", &[BERLIN, CARDS].concat());
    let world = place.start_with(Net::default(), |board| {
        board.listener = Err("port 8080: in use".to_owned());
    });
    let seen = world.until(is_shown);
    assert!(
        log(&seen).contains(&"port 8080: in use"),
        "{:?}",
        log(&seen)
    );
    world.press(0);
    world.shown();
    world.stop();
}

#[test]
fn a_calendar_comes_from_the_phone() {
    let list = "\n[[screens]]\nid = \"calendar\"\nplugin = \"calendar\"\n";
    let (place, world, phone) = dashboard("calendar", list);
    let try_link = |phone: &Phone, address: &str, link: &str| {
        phone.post(&Form::of(&phone.page(address), "id=\"url\"").with(&[("link", link)]))
    };
    let (add, mine) = (
        "/plugins/calendar/calendars/add",
        "/plugins/calendar/calendar?name=Family",
    );
    let refused = try_link(&phone, add, "https://example.com/other.ics");
    assert!(said(&refused.text()).contains("example.com"));
    let found = try_link(&phone, add, "https://example.com/family.ics").text();
    assert!(said(&found).contains("Dentist"), "{}", said(&found));
    assert!(place.settings().calendars.is_empty());
    phone
        .post(&Form::of(&found, "id=\"edit\"").with(&[("name", "Family")]))
        .next();
    assert_eq!(place.settings().calendars.len(), 1);
    phone.show("calendar");
    assert_eq!(world.shown().0, "calendar");
    let has_event = |place: &Place| {
        let data = serde_json::to_string(&place.last("calendar").data).unwrap();
        data.contains("Dentist")
    };
    assert!(has_event(&place));
    world.stop();

    // The link was made anew elsewhere.
    let net = Net::default();
    net.fail(&[("family.ics", ErrorKind::Status(404))]);
    let world = place.start_with(net, |_| {});
    let phone = world.phone(phone.token.as_ref().unwrap());
    eventually("a mark", || phone.marked() == ["calendar"]);
    assert!(phone.problems().contains("Family"));
    let found = try_link(&phone, mine, "https://example.com/new.ics").text();
    phone.post(&Form::of(&found, "id=\"edit\"")).next();
    eventually("no mark", || phone.marked().is_empty());
    world.stop();
    let world = place.start();
    world.shown();
    let phone = world.phone(phone.token.as_ref().unwrap());
    phone.show("calendar");
    world.shown();
    assert!(has_event(&place));
    world.stop();
}

#[test]
fn a_calendar_comes_from_a_file() {
    let list = "\n[[screens]]\nid = \"calendar\"\nplugin = \"calendar\"\n";
    let (place, world, phone) = dashboard("calendar-file", list);
    let send = |address: &str, title: &str| {
        let page = phone.page(address);
        let form = page
            .split("<form")
            .find(|form| form.contains("type=\"file\""));
        let action = attribute(form.unwrap(), "action").unwrap();
        let day = "20261230";
        let body = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"calendar\"; filename=\"club.ics\"\r\n\r\n\
             BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{day}\r\nSUMMARY:{title}\r\n\
             END:VEVENT\r\nEND:VCALENDAR\r\n\r\n--edge--\r\n"
        );
        let kind = "Content-Type: multipart/form-data; boundary=edge\r\n";
        phone.send("POST", &action, kind, body.as_bytes()).unwrap()
    };
    let files = || {
        let files = fs::read_dir(place.file("calendars")).unwrap();
        files.map(|its| its.unwrap().path()).collect::<Vec<_>>()
    };
    let add = "/plugins/calendar/calendars/add/file";
    let found = send(add, "Regatta").text();
    assert!(said(&found).contains("Regatta"), "{}", said(&found));
    phone.post(&Form::of(&found, "id=\"edit\"")).next();
    assert_eq!(place.settings().calendars[0].name, "club");
    let first = files();
    assert_eq!(first.len(), 1);
    assert!(
        said(&phone.page("/plugins/calendar/calendar?name=club"))
            .contains("does not update itself")
    );

    let newer = send(&format!("{add}?replace=club"), "Training").text();
    assert_eq!(files().len(), 2);
    phone.post(&Form::of(&newer, "id=\"edit\"")).next();
    let second = files();
    assert!(second.len() == 1 && second != first);
    send(add, "Never saved");
    world.stop();

    // A slip in the settings: those before them are used, which name another file.
    let settings = place.read("settings.toml");
    place.write("settings.toml", &format!("{settings}\n["));
    let world = place.start();
    world.shown();
    world.stop();
    assert!(files().contains(&second[0]));
    place.write("settings.toml", &settings);

    let world = place.start();
    world.shown();
    assert_eq!(files(), second, "the next start tidies up");
    let phone = world.phone(phone.token.as_ref().unwrap());
    phone.show("calendar");
    assert_eq!(world.shown().0, "calendar");
    let data = serde_json::to_string(&place.last("calendar").data).unwrap();
    assert!(
        data.contains("Training") && !data.contains("Regatta"),
        "{data}"
    );
    let page = phone.page("/plugins/calendar/calendar?name=club");
    phone
        .post(&Form::of(&page, "value=\"calendar-remove\""))
        .next();
    assert!(files().is_empty());
    world.stop();
}

/// What a made-up server for calendars says about one of its addresses.
fn dav(address: &str, properties: &str) -> String {
    format!(
        "<d:response><d:href>{address}</d:href><d:propstat><d:prop>{properties}</d:prop>\
         <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
    )
}

/// The way of the tool with a real server, its certificate included.
#[test]
fn a_program_at_home_connects_calendars() {
    const IS_CALENDAR: &str = "<d:resourcetype><d:collection/><c:calendar/></d:resourcetype>";
    let all = |responses: &str| {
        let space = "xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\"";
        let body = format!("<d:multistatus {space}>{responses}</d:multistatus>");
        reply("207 Multi-Status\r\nContent-Type: application/xml", &body)
    };
    let server = serve(move |path, head| {
        // "mila:sesame".
        if !head.contains("Basic bWlsYTpzZXNhbWU=") {
            return reply("401 Unauthorized\r\nWWW-Authenticate: Basic", "");
        }
        let home = "<c:calendar-home-set><d:href>/home/</d:href></c:calendar-home-set>";
        let choir = format!("{IS_CALENDAR}<d:displayname>Choir</d:displayname>");
        let trips = format!("{IS_CALENDAR}<d:displayname>Trips</d:displayname>");
        all(&match (path, head.starts_with("REPORT")) {
            ("/", _) => dav("/", home),
            ("/home/", _) => dav("/home/choir/", &choir) + &dav("/home/trips/", &trips),
            (_, true) => format!("<c:calendar-data>{CALENDAR}</c:calendar-data>"),
            _ => String::new(),
        })
    });
    let device = device::device("");
    *device.reply.lock().unwrap() = all(&dav("/", IS_CALENDAR));

    let list = "\n[[screens]]\nid = \"calendar\"\nplugin = \"calendar\"\n";
    let place = Place::new("program-calendars", &[BERLIN, CARDS, list].concat());
    let token = place.phone();
    let world = place.start_with(Net::default(), |board| {
        board.fetch = Arc::new(Live::new(Reach::ThisComputerToo, LIMIT));
    });
    world.shown();
    let phone = world.phone(&token);
    let ask = |address: &str, body: Value| {
        let answer = phone.ask("POST", address, &body.to_string());
        let text = answer.text();
        assert!(!text.contains("sesame") && !text.contains("mila"), "{text}");
        (answer.status, json(&text))
    };
    let account = |body: Value| ask("/api/calendars/account", body);
    let sign_in = |address: &str, password: &str| {
        let typed = json!({ "address": address, "user": "mila", "password": password });
        account(json!({ "sign_in": typed }))
    };
    let names = || {
        let calendars = place.settings().calendars.into_iter();
        calendars.map(|its| its.name).collect::<Vec<_>>()
    };

    let (status, refused) = sign_in(&server.url, "wrong");
    assert_eq!((status, &refused["field"]), (422, &json!("password")));
    let (status, found) = sign_in(&server.url, "sesame");
    assert_eq!(status, 200, "{found}");
    let choice = json!({ "tried": found["tried"], "calendars": [0] });
    let (status, answer) = account(json!({ "choose": choice }));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(names(), ["Choir"]);
    phone.show("calendar");
    eventually("its events", || {
        let told = json(&phone.page("/api/calendars"));
        told["calendars"][0]["events"][0]["title"] == "Dentist"
    });

    let (status, strange) = sign_in(&device.url, "sesame");
    assert_eq!(
        (status, &strange["error"]),
        (409, &json!("unknown_certificate"))
    );
    assert!(device.heard.lock().unwrap().is_empty());
    let print = &strange["certificate"]["fingerprint"];
    let print = json!({ "tried": strange["tried"], "fingerprint": print });
    let (status, found) = account(json!({ "trust": print }));
    assert_eq!(status, 200, "{found}");
    let (status, answer) = account(json!({ "choose": { "tried": found["tried"] } }));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(names().len(), 2);

    for name in names() {
        let (status, answer) = ask("/api/calendars/change", json!({ "disconnect": name }));
        assert_eq!(status, 200, "{answer}");
    }
    let settings = place.settings();
    assert!(settings.calendars.is_empty() && settings.accounts.is_empty());
    assert!(!place.read("settings.toml").contains("sesame"));
    world.stop();
}

/// Nothing can be drawn until its events have come.
#[test]
fn a_program_hears_that_the_first_calendar_draws() {
    let list = "\n[[screens]]\nid = \"calendar\"\nplugin = \"calendar\"\n";
    let place = Place::new("first-calendar", &[BERLIN, list].concat());
    let token = place.phone();
    let world = place.start();
    assert_eq!(world.shown().0, "notice");
    let phone = world.phone(&token);
    let link = r#"{"link": "https://example.com/family.ics", "name": "Family"}"#;
    let answer = json(&phone.ask("POST", "/api/calendars", link).text());
    assert_eq!(answer["result"], "drawing", "{answer}");
    assert_eq!(world.shown().0, "calendar");
    world.stop();
}

#[test]
fn the_panel_alone_is_for_this_computer() {
    let place = Place::new("alone", &[BERLIN, WEATHER, CARDS].concat());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let world = place.start_with(Net::default(), |board| board.alone = Some(listener));
    assert_eq!(world.shown().0, "weather");
    let here = Phone {
        port,
        ..world.stranger()
    };
    let page = here.page("/");
    for (method, address) in links("/", &page.replace("data:,", "https://")) {
        assert_eq!(here.ask(method, &address, "").status, 200, "{address}");
    }
    eventually("the picture", || {
        here.get("/picture").body.starts_with(b"\x89PNG")
    });
    for down in [true, false] {
        let press = format!("{{\"button\":{{\"place\":0,\"down\":{down}}}}}");
        assert_eq!(here.ask("POST", "/input", &press).status, 204);
    }
    assert_eq!(world.shown().0, "one");
    let elsewhere = Phone {
        host: "192.0.2.10",
        ..here
    };
    assert_eq!(elsewhere.get("/").status, 403);
    let pages = Phone {
        host: "localhost",
        ..world.stranger()
    };
    assert_ne!(pages.get("/").status, 403);
    world.stop();
}

/// A photo with one colour.
fn photo((width, height): (u32, u32), color: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = color;
    let rgba = [r, g, b, 255].repeat((width * height) as usize);
    let bitmap = Bitmap::from_raw(width, height, rgba).unwrap();
    let mut file = Vec::new();
    takumi::write_image(&bitmap, &mut file, OutputFormat::Png).unwrap();
    file
}

/// Changes a list or a message on the page of its plugin.
#[track_caller]
fn write(phone: &Phone, address: &str, field: &str, texts: &[&str]) -> String {
    let mut form = Form::of(&phone.page(address), "id=\"edit\"").without(field);
    let texts = texts
        .iter()
        .map(|text| (field.to_owned(), (*text).to_owned()));
    form.fields.extend(texts);
    phone.post(&form).next().to_owned()
}

#[track_caller]
fn upload(phone: &Phone, photo: &[u8]) -> String {
    let reply = phone.try_ask("POST", "/photos/photos", photo).unwrap();
    assert_eq!(reply.status, 201, "{}", reply.text());
    let name: Value = serde_json::from_slice(&reply.body).unwrap();
    name["name"].as_str().unwrap().to_owned()
}

/// The open tasks and those that are done, as the file says.
#[cfg(feature = "scripts")]
fn tasks(place: &Place) -> [Vec<String>; 2] {
    let states: Value = serde_json::from_str(&place.read("states.json")).unwrap_or_default();
    let lines = states["tasks"]["tasks"].as_array().cloned();
    let (done, open): (Vec<_>, _) = lines
        .unwrap_or_default()
        .into_iter()
        .partition(|line| !line["done"].is_null());
    let texts = |lines: Vec<Value>| {
        let texts = lines.iter().map(|line| line["text"].as_str().unwrap());
        texts.map(str::to_owned).collect()
    };
    [open, done].map(texts)
}

#[cfg(feature = "scripts")]
#[test]
fn an_evening_at_home() {
    let place = Place::new("evening", "");
    let token = place.phone();
    let world = place.start();
    let phone = world.phone(&token);
    assert_eq!(world.shown().0, "notice");
    set_up(&place, &world, &phone);

    // A message comes with its plugin, and goes with a press.
    let next = write(&phone, "/plugins/add/note", "input.text", &["Soup & bread"]);
    assert_eq!(next, "/plugins/note/added?saved=draws");
    assert_eq!(world.shown().0, "note");
    assert_eq!(place.last("note").state["message"]["text"], "Soup & bread");
    assert!(said(&phone.page(&next)).contains("The note is sent"));
    assert!(said(&phone.page("/")).contains("Until 21:0"));
    world.press(1);
    assert_eq!(world.shown().0, "today");
    assert!(!said(&phone.page("/plugins/note")).contains("Soup & bread"));

    // The list waits with the others until somebody opens it.
    let three = ["Bulbs", "Plumber", "Cake"];
    let next = write(&phone, "/plugins/tasks", "input.new", &three);
    assert_eq!(next, "/plugins/tasks?saved=still");
    phone.show("tasks");
    assert_eq!(world.shown().0, "tasks");
    // A press on the frame and the phone at once.
    let mut form = Form::of(&phone.page("/plugins/tasks"), "id=\"edit\"");
    form = form.with(&[("input.new", "Lemon tree")]);
    let first = form.fields.iter().find(|(_, text)| text == "Plumber");
    let first = first.unwrap().0.clone();
    world.press(1);
    phone
        .post(&form.with(&[(&first, "Call the plumber")]))
        .next();
    let expected = [
        vec!["Call the plumber", "Cake", "Lemon tree"],
        vec!["Bulbs"],
    ];
    eventually("both changes", || tasks(&place) == expected);
    eventually("both on the panel", || {
        world.seen.try_iter().for_each(drop);
        let state = &place.last("tasks").state["tasks"];
        state.as_array().unwrap().len() == 4 && !state[0]["done"].is_null()
    });

    let next = phone.save("/plugins/add/photos", "id=\"edit\"", &[]);
    // The panel may still draw the list.
    assert!(next.starts_with("/plugins/photos/added?"), "{next}");
    let names = [[255, 0, 0], [0, 0, 255]].map(|color| upload(&phone, &photo((80, 48), color)));
    let page = phone.page("/plugins/photos");
    let places = names.each_ref().map(|name| {
        let link = format!("href=\"/plugins/photos/photos/{name}\"");
        plain(&page).rfind(&link).expect("it hangs on the wall")
    });
    assert!(places[1] < places[0], "the newest first");
    phone.show("photos");
    while world.shown().0 != "photos" {}

    // The power goes while a message hangs. A third of its hour is over.
    write(&phone, "/plugins/note", "input.text", &["Back at eight"]);
    assert_eq!(world.shown().0, "note");
    world.wait(HOUR / 3);
    world.stop();
    let later = Arc::new(AtomicI64::new(HOUR / 3));
    let mut world = place.start_with(Net::default(), |board| {
        board.clock = clock(place.0.join("clock"), later.clone());
    });
    world.later = later;
    let phone = world.phone(&token);
    assert_eq!(world.shown().0, "note");
    assert_eq!(place.last("note").state["message"]["text"], "Back at eight");
    assert_eq!(tasks(&place), expected);
    let page = phone.page("/plugins/photos");
    assert!(names.iter().all(|name| page.contains(name)));
    world.wait(HOUR / 3);
    world.stays();
    world.wait(HOUR / 3 + 60);
    assert_eq!(world.shown().0, "today");
    assert!(said(&phone.page("/plugins/note")).contains("Back at eight"));
    world.stop();
}

static PORTS: AtomicU16 = AtomicU16::new(20_000);

/// The program itself, with a panel that is not there.
struct Program {
    child: Child,
    port: u16,
}

impl Program {
    /// Its log goes to `log` in the folder of the test.
    fn start(place: &Place) -> Program {
        let start = Instant::now();
        while start.elapsed() < LIMIT {
            // It needs two ports, one after the other. The system gives none of these to another test.
            let port = PORTS.fetch_add(2, Ordering::SeqCst) + (std::process::id() % 10_000) as u16;
            if [port, port + 1]
                .iter()
                .any(|&port| TcpListener::bind(("127.0.0.1", port)).is_err())
            {
                continue;
            }
            let log = File::options()
                .create(true)
                .append(true)
                .open(place.0.join("log"));
            let mut child = Command::new(env!("CARGO_BIN_EXE_inkberry"))
                .args(["run".as_ref(), place.file("").as_os_str()])
                .args(["--virtual", "--port", &port.to_string()])
                .stdout(Stdio::null())
                .stderr(log.unwrap())
                .spawn()
                .unwrap();
            while child.try_wait().unwrap().is_none() {
                if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                    return Program { child, port };
                }
                sleep(Duration::from_millis(10));
            }
        }
        panic!("it does not start: {}", place.log());
    }

    fn phone(&self, token: &str) -> Phone {
        Phone {
            port: self.port,
            host: "127.0.0.1",
            token: Some(token.to_owned()),
        }
    }
}

/// Like a loss of power for the program, not for the memory card. None is left when a test fails.
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill(); // an error means that it has ended already
        let _ = self.child.wait();
    }
}

impl Place {
    fn log(&self) -> String {
        fs::read_to_string(self.0.join("log")).unwrap_or_default()
    }
}

const NOTE: &str = "
[[screens]]
id = \"note\"
plugin = \"note\"
";
const PHOTOS: &str = "
[[screens]]
id = \"photos\"
plugin = \"photos\"
";

#[test]
fn the_program_is_killed() {
    let place = Place::new("killed", &[BERLIN, CARDS, NOTE, PHOTOS].concat());
    let token = place.phone();
    let mut written = 0;
    let mut hung: Vec<String> = Vec::new();
    for round in 0..10 {
        let program = Program::start(&place);
        // Everything that was said to be saved is there.
        let phone = program.phone(&token);
        // At once: the site is there a moment before the loop.
        let wall = phone.page("/plugins/photos");
        let note = phone.page("/plugins/note");
        let number = Form::of(&note, "id=\"edit\"").fields;
        let number = number.iter().find(|(name, _)| name == "input.text");
        let number = number.unwrap().1.parse().unwrap_or(0);
        assert!(number >= written, "round {round}: {number} for {written}");
        for name in &hung {
            assert!(wall.contains(name.as_str()), "round {round}: {name}");
        }
        let listed: BTreeSet<_> = wall.split("/photos/photos/").skip(1).collect();
        for name in listed
            .iter()
            .map(|rest| rest.split(['"', '?']).next().unwrap())
        {
            let photo = phone.get(&format!("/photos/photos/{name}"));
            assert_eq!(photo.status, 200, "round {round}: {name} is no whole photo");
        }
        for photo in fs::read_dir(place.file("photos/photos"))
            .into_iter()
            .flatten()
        {
            let file = fs::read(photo.unwrap().path()).unwrap();
            assert!(file.is_empty() || ImageSource::from_bytes(&file).is_ok());
        }

        let messages = program.phone(&token);
        let messages = thread::spawn(move || {
            let mut number = number;
            loop {
                let Ok(page) = messages.try_ask("GET", "/plugins/note", b"") else {
                    return number;
                };
                let form = Form::of(&page.text(), "id=\"edit\"");
                let form = form.with(&[("input.text", &(number + 1).to_string())]);
                match messages.try_ask("POST", &form.action, form.body().as_bytes()) {
                    Ok(reply) => assert_eq!(reply.status, 303),
                    Err(_) => return number,
                }
                number += 1;
            }
        });
        let photos = program.phone(&token);
        let photos = thread::spawn(move || {
            let mut hung = hung;
            loop {
                let file = photo((80, 48), [round * 20, 0, 0]);
                let Ok(reply) = photos.try_ask("POST", "/photos/photos", &file) else {
                    return hung;
                };
                assert_eq!(reply.status, 201);
                let name: Value = serde_json::from_slice(&reply.body).unwrap();
                hung.push(name["name"].as_str().unwrap().to_owned());
                if hung.len() > 4 {
                    // It may be gone without an answer.
                    let address = format!("/photos/photos/{}", hung.remove(0));
                    if photos.try_ask("POST", &address, b"delete=on").is_err() {
                        return hung;
                    }
                }
            }
        });
        sleep(Duration::from_millis(300 + 97 * u64::from(round)));
        drop(program);
        written = messages.join().unwrap();
        hung = photos.join().unwrap();
    }
    assert!(written > 10 && hung.len() > 2, "{written}, {hung:?}");
}

#[test]
fn nothing_private_is_printed() {
    let place = Place::new("private", &[BERLIN, CARDS, NOTE, PHOTOS].concat());
    let token = place.phone();
    let program = Program::start(&place);
    let phone = program.phone(&token);
    write(&phone, "/plugins/note", "input.text", &["a secret"]);
    eventually("the note", || place.log().contains("note: picture in"));
    let form = Form::of(&phone.page("/plugins/note"), "id=\"edit\"");
    let long = "secret ".repeat(30);
    let refused = phone.post(&form.clone().with(&[("input.text", &long)]));
    assert_eq!(refused.status, 422);
    let png = photo((80, 48), [255, 0, 0]);
    let damaged = [&png[..60], b"secret"].concat();
    for (file, status) in [
        (&b"secret"[..], 415),
        (&damaged, 422),
        (&[&png[..], b"secret"].concat(), 201),
    ] {
        let reply = phone.try_ask("POST", "/photos/photos", file).unwrap();
        assert_eq!(reply.status, status, "{}", reply.text());
    }
    // Nobody can write where a folder with something in it is.
    place.write("states.json.new/something", "");
    let refused = phone.post(&form.with(&[("input.text", "another secret")]));
    assert_eq!(refused.status, 500);
    eventually("a problem", || phone.problems().contains("not saved"));
    assert!(!phone.problems().contains("secret"));
    drop(program);
    let log = place.log();
    assert!(log.contains("states.json: "), "{log}");
    assert!(!log.contains("secret"), "{log}");
}

#[cfg(not(feature = "scripts"))]
#[test]
fn an_old_board_has_no_tasks() {
    let place = Place::new("old-board", "");
    let token = place.phone();
    let world = place.start();
    let phone = world.phone(&token);
    assert_eq!(world.shown().0, "notice");
    set_up(&place, &world, &phone);
    let screens = place.settings().screens;
    let ids: Vec<_> = screens.iter().map(|screen| &*screen.id).collect();
    assert_eq!(ids, ["today", "weather", "calendar"]);
    let page = phone.page("/plugins");
    assert!(!page.contains("/plugins/add/tasks"));
    let words = said(&page);
    assert!(words.contains("Tasks"), "{words}");
    assert!(words.contains("“Tasks”: does not run here"), "{words}");

    write(&phone, "/plugins/add/note", "input.text", &["Soup"]);
    assert_eq!(world.shown().0, "note");
    world.press(1);
    assert_eq!(world.shown().0, "today");
    phone.save("/plugins/add/photos", "id=\"edit\"", &[]);
    upload(&phone, &photo((80, 48), [255, 0, 0]));
    phone.show("photos");
    assert_eq!(world.shown().0, "photos");
    world.stop();
}

/// Rates from a site. `more` stands in the manifest.
fn rates(version: &str, more: &str) -> Files {
    let manifest = format!(
        "id = \"rates\"\napi = 1\nname = \"Rates\"\nversion = \"{version}\"\nauthor = \"Mila Brandt\"
update = \"1h\"\n{more}
[[sources]]\nname = \"rates\"\nurl = \"https://example.com/rates\"\nformat = \"json\"\nevery = \"1h\"\n"
    );
    let sample =
        "{ \"now\": \"2026-12-28T08:00:00Z\", \"time_zone\": \"Europe/Berlin\", \"data\": {} }";
    let template = format!("<h1>{version}</h1>");
    [
        ("plugin.toml", &*manifest),
        ("template.html", &template),
        ("samples/day.json", sample),
    ]
    .map(|(path, text)| (path.to_owned(), text.as_bytes().to_vec()))
    .into()
}

/// The page to which a check leads.
#[track_caller]
fn read_by_panel(phone: &Phone, address: &str) -> (String, String) {
    assert!(address.starts_with("/install/"), "{address}");
    let mut next = String::new();
    eventually("the plugin is read", || {
        let reply = phone.get(address);
        next = reply.header("location").unwrap_or_default().to_owned();
        !next.is_empty()
    });
    let page = phone.page(&next);
    (next, page)
}

#[test]
fn a_plugin_by_somebody_else() {
    const REPO: &str = "github.com/mila-example/inkberry-rates";
    let place = Place::new("others", &[BERLIN, WEATHER].concat());
    let token = place.phone();
    let net = Net::default();
    net.hosts
        .push(REPO, &["refs/heads/main"], &rates("1.0.0", ""));
    let world = place.start_with(net, |_| {});
    let phone = world.phone(&token);
    assert_eq!(world.shown().0, "weather");
    let mut lines = Vec::new();

    let wrong = "https://github.com/mila-example/private-name";
    let next = phone.save("/plugins", "name=\"link\"", &[("link", wrong)]);
    eventually("the page says no", || {
        let page = phone.get(&next);
        page.status == 200 && said(&page.text()).contains("github.com")
    });

    // From the link in a message to the panel.
    let message = format!("Look at https://{REPO}, it is nice");
    let next = phone.save("/plugins", "name=\"link\"", &[("link", &message)]);
    let (address, page) = read_by_panel(&phone, &next);
    let words = said(&page);
    assert!(words.contains("Install “Rates”?"), "{words}");
    assert!(words.contains("Asks example.com"), "{words}");
    let picture = phone.get(&format!("{address}/picture"));
    assert_eq!(picture.header("content-type"), Some("image/png"));
    assert!(
        !place.file("plugins/rates").exists(),
        "nobody has agreed yet"
    );
    let install = Form::of(&page, "name=\"seen\"");
    let next = phone.post(&install).next().to_owned();
    assert_eq!(next, "/plugins/add/rates?installed");
    assert_eq!(phone.post(&install).next(), next, "pressed twice");
    phone.save(&next, "id=\"edit\"", &[]);
    phone.show("rates");
    eventually("rates on the panel", || !place.asked("rates").is_empty());

    // The new version wants more.
    let new = rates("1.1.0", "uses = [\"place\"]");
    world.net.hosts.push(REPO, &["refs/heads/main"], &new);
    let next = phone.ask("POST", "/origin/rates/update", "");
    let (_, page) = read_by_panel(&phone, next.next());
    let words = said(&page);
    assert!(words.contains("“Rates” wants to do more"), "{words}");
    assert!(words.contains("Allow and update"), "{words}");
    assert!(place.read("plugins/rates/plugin.toml").contains("1.0.0"));
    let next = phone.post(&Form::of(&page, "name=\"seen\""));
    assert_eq!(next.next(), "/plugins?updated=rates");
    assert!(place.read("plugins/rates/plugin.toml").contains("1.1.0"));
    eventually("the new version is drawn", || {
        place.last("rates").plugin.template.contains("1.1.0")
    });

    // From a file the same version is no news.
    let file = tar(&rates("1.1.0", "uses = [\"place\"]"));
    let start = "--edge\r\nContent-Disposition: form-data; name=\"archive\"; \
                 filename=\"private-name.zip\"\r\n\r\n";
    let body = [start.as_bytes(), &file, b"\r\n--edge--\r\n"].concat();
    let kind = "Content-Type: multipart/form-data; boundary=edge\r\n";
    let reply = phone.send("POST", "/install/file", kind, &body).unwrap();
    let (_, page) = read_by_panel(&phone, reply.next());
    assert!(
        said(&page).contains("From now on it comes from private-name.zip"),
        "{}",
        said(&page)
    );
    lines.extend(world.stop());

    let world = place.start();
    let phone = world.phone(&token);
    assert_eq!(world.shown().0, "weather");
    let hidden = fs::read_dir(place.file("plugins")).unwrap();
    let names = hidden.map(|its| its.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    assert_eq!(names, ["card", "rates"]);
    phone.show("rates");
    while world.shown().0 != "rates" {}
    let next = phone.ask("POST", "/origin/rates/delete", "");
    assert_eq!(next.next(), "/plugins?uninstalled=Rates");
    assert!(!place.file("plugins/rates").exists());
    assert_eq!(place.settings().screens.len(), 1);
    assert_eq!(phone.get("/origin/rates").status, 404);
    while world.shown().0 != "weather" {}
    lines.extend(world.stop());

    let world = place.start();
    assert_eq!(world.shown().0, "weather");
    lines.extend(world.stop());
    for line in log(&lines) {
        for private in ["mila", "inkberry-rates", "private-name", "github"] {
            assert!(!line.contains(private), "{line}");
        }
    }
}

#[test]
fn one_press_on_a_card() {
    const REPO: &str = "github.com/example/plugins";
    let place = Place::new("listed", &[BERLIN, WEATHER].concat());
    let token = place.phone();
    let net = Net::default();
    let files = rates("1.0.0", "");
    let below = files.iter().map(|(path, bytes)| {
        let file = place.file(&format!("other/{path}"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
        (format!("plugins/rates/{path}"), bytes.clone())
    });
    let commit = net
        .hosts
        .push(REPO, &["refs/heads/main"], &below.collect::<Files>());
    let entry = json!({
        "id": "rates", "link": format!("https://{REPO}/tree/main/plugins/rates"), "commit": commit,
        "sha256": hash(&place.file("other")).unwrap(), "version": "1.0.0", "author": "Mila Brandt",
        "licence": "MIT", "category": "finance", "name": { "en": "Rates" }, "about": {},
        "may": { "sites": [{ "whom": "example.com", "every_minutes": 60 }] },
        "picture": "rates-1a2b3c4d.png",
    });
    let list = json!({ "format": 1, "plugins": [entry] }).to_string();
    fs::create_dir_all(place.file("catalog")).unwrap();
    fs::write(place.file("catalog/plugins.json"), list).unwrap();
    let world = place.start_with(net, |_| {});
    let phone = world.phone(&token);

    // It is read after the pages have opened.
    eventually("the list", || {
        phone.page("/catalog").contains("value=\"rates\"")
    });
    let next = phone.save("/catalog", "value=\"rates\"", &[("id", "rates")]);
    let (address, page) = read_by_panel(&phone, &next);
    assert_eq!(address, "/plugins/add/rates?installed");
    assert!(said(&page).contains("It is installed."), "{}", said(&page));
    assert!(place.file("plugins/rates/.source.json").exists());
    phone.save(&address, "id=\"edit\"", &[]);
    phone.show("rates");
    eventually("rates on the panel", || !place.asked("rates").is_empty());
    world.stop();
}

type Look = Arc<Mutex<Result<(), Cause>>>;

/// The panel is missing, and a look at it finds what the test says. So many looks count.
fn missing(first: &Cause, look: &Look, looks: &Arc<AtomicI64>) -> impl FnOnce(&mut Board) + use<> {
    let (cause, look, looks) = (first.clone(), look.clone(), looks.clone());
    |board| {
        board.description = known()[0].clone();
        board.light = None;
        board.display = Err(Missing {
            cause,
            look: Box::new(move || {
                looks.fetch_add(1, Ordering::SeqCst);
                look.lock().unwrap().clone()
            }),
            first: Duration::from_millis(50),
            every: Duration::from_millis(50),
        });
    }
}

fn not_found() -> Cause {
    Cause::new(Kind::NotFound, "the EEPROM of the panel: no answer")
}

#[test]
fn without_its_panel_the_pages_are_open() {
    let place = Place::new("no-panel", &[BERLIN, CARDS].concat());
    let token = place.phone();
    let look: Look = Arc::new(Mutex::new(Err(not_found())));
    let looks = Arc::default();
    let world = place.start_with(Net::default(), missing(&not_found(), &look, &looks));
    let phone = world.phone(&token);
    let mut seen = world.until(|seen| matches!(seen, Seen::Log(line) if line.contains("EEPROM")));
    assert!(said(&phone.page("/")).contains("The panel is not found"));
    let next = phone.save("/settings/language", "id=\"edit\"", &[("lang", "de")]);
    assert_eq!(next, "/settings/language?saved=still");
    assert_eq!(place.settings().lang.as_deref(), Some("de"));
    phone.save("/settings/language", "id=\"edit\"", &[("lang", "en")]);
    let next = phone.save("/plugins/one", "id=\"edit\"", &[("theme", "board")]);
    assert_eq!(next, "/plugins/one?saved=still");
    assert!(said(&phone.page(&next)).contains("Nothing on the panel changes now"));

    // The loop tries all the same, but it neither shows nor says anything.
    world.tell(Event::Command(Wish::Code { new: true }));
    seen.extend(world.until(|seen| matches!(seen, Seen::Log(line) if line.starts_with("home: "))));
    assert_eq!(place.code("home"), "00000000", "nobody could read one");
    let before = looks.load(Ordering::SeqCst);
    eventually("looks", || looks.load(Ordering::SeqCst) > before + 3);
    let problems = phone.problems();
    assert!(problems.contains("The panel is not found"), "{problems}");
    assert!(!problems.contains("does not draw"), "{problems}");
    let status: Value = serde_json::from_str(&phone.get("/status").text()).unwrap();
    assert_eq!(
        (&status["version"], &status["drawing"]),
        (&0.into(), &Value::Null)
    );
    assert_eq!(world.stranger().get("/").status, 401);
    let reply = world.stranger().ask("POST", "/sign-in", "code=00000000");
    assert_eq!(reply.status, 401);
    assert!(reply.header("set-cookie").is_none());

    // Another reason has other words.
    *look.lock().unwrap() = Err(Cause::new(Kind::Taken, "pin 8 is in use"));
    eventually("other words", || {
        phone.problems().contains("cannot be reached")
    });
    let before = looks.load(Ordering::SeqCst);
    eventually("looks", || looks.load(Ordering::SeqCst) > before + 3);
    seen.extend(world.stop());
    let lines = log(&seen);
    let of_panel = lines.iter().filter(|line| {
        ["EEPROM", "pin 8", "panel:", "blinks", "anew"]
            .iter()
            .any(|part| line.contains(part))
    });
    let expected = ["the EEPROM of the panel: no answer", "pin 8 is in use"];
    assert_eq!(of_panel.copied().collect::<Vec<_>>(), expected);
    assert_eq!(place.read("panel.json"), "");
}

#[test]
fn a_panel_that_comes_back_ends_the_run() {
    let place = Place::new("panel-back", &[BERLIN, CARDS].concat());
    let token = place.phone();
    let look: Look = Arc::new(Mutex::new(Err(not_found())));
    let looks = Arc::default();
    let world = place.start_with(Net::default(), missing(&not_found(), &look, &looks));
    let phone = world.phone(&token);
    phone.save("/settings/language", "id=\"edit\"", &[("lang", "de")]);
    *look.lock().unwrap() = Ok(());
    assert_eq!(world.thread.join().unwrap(), Ok(End::Found));
    assert_eq!(place.settings().lang.as_deref(), Some("de"));

    // A signal that comes before is the usual end.
    *look.lock().unwrap() = Err(not_found());
    let world = place.start_with(Net::default(), missing(&not_found(), &look, &looks));
    world.sender.send(Message::Stop).unwrap();
    assert_eq!(world.thread.join().unwrap(), Ok(End::Stopped));
}

/// At most one that could be wrong each minute.
#[test]
fn a_panel_that_was_found_in_vain_is_looked_for_later() {
    let first = |is_started_anew| {
        let missing = Missing::new(not_found(), || Ok(()), is_started_anew);
        assert_eq!(missing.every, Duration::from_secs(10));
        missing.first
    };
    assert_eq!(first(false), Duration::from_secs(10));
    assert_eq!(first(true), Duration::from_secs(60));
}

#[test]
fn a_panel_without_buttons_gets_no_address_while_it_is_missing() {
    let place = Place::new("no-bare-panel", &[BERLIN, CARDS].concat());
    place.phone();
    let look: Look = Arc::new(Mutex::new(Err(not_found())));
    let missing = missing(&not_found(), &look, &Arc::default());
    let world = place.start_with(Net::default(), |board| {
        missing(board);
        bare("first")(board);
    });
    world.until(|seen| matches!(seen, Seen::Log(line) if line.starts_with("one: picture")));
    world.stop();
    assert!(place.asked("home").is_empty());
}

#[test]
fn the_panel_is_remembered() {
    let place = Place::new("remembered", &[BERLIN, CARDS].concat());
    let inode = || fs::metadata(place.file("panel.json")).unwrap().ino();
    let world = place.start();
    world.shown();
    world.stop();
    assert_eq!(place.read("panel.json"), format!("\"{}\"", inky().id));
    let first = inode();
    let world = place.start();
    world.shown();
    world.stop();
    assert_eq!(inode(), first, "the card need not be written again");
    let other = known().iter().find(|its| its.id != inky().id).unwrap();
    place.write("panel.json", &format!("\"{}\"", other.id));
    place.start().stop();
    assert_eq!(place.read("panel.json"), format!("\"{}\"", inky().id));
}

/// From the address to the data, with a certificate that the device has made itself.
#[cfg(feature = "scripts")]
#[test]
fn a_device_with_its_own_certificate() {
    let device = device::device(r#"{ "nodes": 3 }"#);
    let list = "\n[[screens]]\nid = \"rack\"\nplugin = \"rack\"\n";
    let place = Place::new("device", &[BERLIN, list].concat());
    let manifest = r#"
        id = "rack"
        api = 1
        inkberry = "0.2.0"
        name = "Rack"
        update = "1h"
        settings = [
            { key = "address", type = "address", label = "Address" },
            { key = "token", type = "secret", label = "Token" },
        ]
        [[sources]]
        name = "it"
        load = "load.js"
        every = "1h"
    "#;
    let code = "export const load = async ({ settings: { address, token } }) =>
        (await fetch(address, { headers: { Authorization: token } })).json();";
    place.write("plugins/rack/plugin.toml", manifest);
    place.write("plugins/rack/template.html", "{{ data.it.nodes }}");
    place.write("plugins/rack/load.js", code);
    let token = place.phone();
    let start = || {
        place.start_with(Net::default(), |board| {
            board.fetch = Arc::new(Live::new(Reach::ThisComputerToo, LIMIT));
        })
    };
    let world = start();
    let phone = world.phone(&token);
    let (page, trust) = ("/plugins/rack", "id=\"trust\"");
    let typed = [("settings.address", &*device.url), ("secret.token", "k3y")];
    let next = phone.save(page, "id=\"edit\"", &typed);
    assert!(next.starts_with("/plugins/rack?saved"), "{next}");
    eventually("the question", || phone.page(page).contains(trust));
    assert!(phone.problems().contains("a certificate"));
    assert_eq!(*device.heard.lock().unwrap(), [""; 0]);

    // At once, and not at the next time of its source.
    phone.save(page, trust, &[]);
    let is_drawn = || {
        let asked = place.asked("rack").pop();
        asked.is_some_and(|its| its.data["it"] == json!({ "nodes": 3 }))
    };
    eventually("the data", is_drawn);
    assert!(device.heard.lock().unwrap()[0].contains("k3y"));
    assert!(!phone.page(page).contains(trust));

    world.stop();
    device.heard.lock().unwrap().clear();
    *device.identity.lock().unwrap() = device::Identity::new();
    let world = start();
    let phone = world.phone(&token);
    eventually("another question", || {
        phone.page(page).contains("still your device")
    });
    assert_eq!(*device.heard.lock().unwrap(), [""; 0]);

    phone.save(page, "value=\"remove\"", &[]);
    assert!(!place.read("settings.toml").contains(&device.site));
    world.stop();
}
