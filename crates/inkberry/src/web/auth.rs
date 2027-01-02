//! Who may see and change what: the code on the panel, and the phones that have used one. It has no
//! clock and no files.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

use jiff::civil::Date;
use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

const CODES: u64 = 100_000_000;
pub const DIGITS: usize = 8;
/// How long a code counts that does not last as long as its picture.
const CODE_TIME: Duration = Duration::from_secs(10 * 60);
/// How many wrong tries end a code for the address they come from, and for everyone.
const TRIES_EACH: u32 = 5;
const TRIES: u32 = 20;
/// Of the name of a computer, in letters.
const LONGEST_NAME: usize = 40;
/// Between two codes for strangers. It doubles with each.
const SHORTEST_PAUSE: Duration = Duration::from_secs(60);
const LONGEST_PAUSE: Duration = Duration::from_secs(60 * 60);
const MOST_PHONES: usize = 20;
/// What a User-Agent may contain, and so the name of the phone. That of an iPhone contains `Mac`
/// too, and that of an Android phone `Linux`.
const DEVICES: [&str; 6] = ["iPhone", "iPad", "Android", "Windows", "Mac", "Linux"];

pub struct Auth {
    phones: Vec<Phone>,
    /// None: used, or gone with its picture.
    code: Option<Code>,
    /// From when on a stranger gets the next code.
    next: Duration,
    /// How long the one after that has to wait.
    pause: Duration,
    /// Without a panel nobody could read a code, so there is none.
    has_panel: bool,
}

struct Code {
    digits: String,
    made: Duration,
    /// As long as its picture.
    lasts: bool,
    on_panel: bool,
    /// The wrong tries of each address.
    wrong: BTreeMap<IpAddr, u32>,
}

/// A phone or computer that is signed in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    pub id: u32,
    /// The SHA-256 of its token. The token itself is only in its cookie.
    pub hash: String,
    pub name: String,
    /// None: the clock was not set, as for `seen`.
    pub since: Option<Date>,
    /// The last day on which it opened a page.
    pub seen: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    Wrong,
    /// The code is used, too old or not there, or there were twenty wrong tries, or five from this
    /// address.
    Over,
}

/// What a wish for a code leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    New,
    /// The code on the panel counts, also for this address.
    Shown,
    Wait(Duration),
}

/// A code that counts for someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Valid {
    pub on_panel: bool,
    /// None: as long as its picture.
    pub until: Option<Duration>,
}

impl Code {
    fn counts(&self, now: Duration) -> bool {
        let in_time = self.lasts || now < self.made + CODE_TIME;
        in_time && self.wrong.values().sum::<u32>() < TRIES
    }

    fn counts_for(&self, from: IpAddr, now: Duration) -> bool {
        let wrong = self.wrong.get(&from).copied().unwrap_or_default();
        self.counts(now) && wrong < TRIES_EACH
    }
}

impl Auth {
    pub fn new(phones: Vec<Phone>) -> Auth {
        Auth {
            phones,
            code: None,
            next: Duration::ZERO,
            pause: SHORTEST_PAUSE,
            has_panel: true,
        }
    }

    /// Makes no codes from now on.
    pub fn without_panel(self) -> Auth {
        Auth {
            has_panel: false,
            ..self
        }
    }

    /// The code for a picture: a new one if asked for, or if the old one no longer counts.
    /// `lasts`: as long as its picture instead of 10 minutes.
    pub fn code(&mut self, now: Duration, new: bool, lasts: bool) -> String {
        if !self.has_panel {
            return "0".repeat(DIGITS);
        }
        if let Some(code) = &mut self.code {
            code.lasts = lasts;
            if !new && code.counts(now) {
                return code.digits.clone();
            }
        }
        let digits = format!("{:0DIGITS$}", u64::from_ne_bytes(random()) % CODES);
        self.code = Some(Code {
            digits: digits.clone(),
            made: now,
            lasts,
            on_panel: false,
            wrong: BTreeMap::new(),
        });
        digits
    }

    /// Whether the picture with the code is on the panel. When it goes, a code that `lasts` ends.
    pub fn on_panel(&mut self, visible: bool) {
        if !visible {
            self.code.take_if(|code| code.lasts);
        }
        if let Some(code) = &mut self.code {
            code.on_panel = visible;
        }
    }

    /// Whether there is a code that counts for this address.
    pub fn valid(&self, now: Duration, from: IpAddr) -> Option<Valid> {
        let code = self.code.as_ref();
        code.filter(|code| code.counts_for(from, now))
            .map(|code| Valid {
                on_panel: code.on_panel,
                until: (!code.lasts).then(|| code.made + CODE_TIME),
            })
    }

    /// A signed-in phone never waits.
    pub fn ask(&mut self, now: Duration, from: IpAddr, signed_in: bool) -> Ask {
        let mut code = self.code.iter();
        if code.any(|code| code.on_panel && code.counts_for(from, now)) {
            return Ask::Shown;
        }
        if signed_in {
            return Ask::New;
        }
        if now < self.next {
            return Ask::Wait(self.next - now);
        }
        self.next = now + self.pause;
        self.pause = (2 * self.pause).min(LONGEST_PAUSE);
        Ask::New
    }

    /// Lets a browser in. `browser` is its User-Agent, of which the name is made.
    pub fn sign_in(
        &mut self,
        digits: &str,
        from: IpAddr,
        browser: &str,
        old: Option<&str>,
        now: Duration,
        today: Option<Date>,
    ) -> Result<String, Denied> {
        self.let_in(digits, from, device(browser), old, now, today)
    }

    /// Gives the token for the cookie. `name` gets a number from the second one on; `old` is the
    /// cookie that the phone still has, whose entry is replaced.
    pub fn let_in(
        &mut self,
        digits: &str,
        from: IpAddr,
        name: &str,
        old: Option<&str>,
        now: Duration,
        today: Option<Date>,
    ) -> Result<String, Denied> {
        let code = self.code.as_mut().ok_or(Denied::Over)?;
        if !code.counts_for(from, now) {
            return Err(Denied::Over);
        }
        let typed = digits.chars().filter(|sign| !sign.is_whitespace());
        if !typed.eq(code.digits.chars()) {
            *code.wrong.entry(from).or_default() += 1;
            return Err(match code.counts_for(from, now) {
                true => Denied::Wrong,
                false => Denied::Over,
            });
        }
        self.code = None;
        self.next = Duration::ZERO;
        self.pause = SHORTEST_PAUSE;
        Ok(self.add(name, old, today))
    }

    /// The phone, and whether its day has changed, which is worth saving.
    pub fn phone(&mut self, token: &str, today: Option<Date>) -> Option<(Phone, bool)> {
        let hash = hash(token);
        let phone = self.phones.iter_mut().find(|phone| phone.hash == hash)?;
        let changed = today.is_some() && phone.seen != today;
        if changed {
            phone.seen = today;
        }
        Some((phone.clone(), changed))
    }

    pub fn remove(&mut self, id: u32) {
        self.phones.retain(|phone| phone.id != id);
    }

    /// All but this one.
    pub fn remove_others(&mut self, id: u32) {
        self.phones.retain(|phone| phone.id == id);
    }

    pub fn phones(&self) -> &[Phone] {
        &self.phones
    }

    /// Adds a phone and gives its token.
    fn add(&mut self, name: &str, old: Option<&str>, today: Option<Date>) -> String {
        if let Some(old) = old.map(hash) {
            self.phones.retain(|phone| phone.hash != old);
        }
        while self.phones.len() >= MOST_PHONES {
            let longest = self
                .phones
                .iter()
                .min_by_key(|phone| (phone.seen, phone.id));
            self.remove(longest.expect("there are many").id);
        }
        let token = hex(&random::<32>());
        let last = self.phones.iter().map(|phone| phone.id).max();
        self.phones.push(Phone {
            id: last.unwrap_or_default() + 1,
            hash: hash(&token),
            name: self.free_name(name),
            since: today,
            seen: today,
        });
        token
    }

    /// The name, with a number from the second one on.
    fn free_name(&self, name: &str) -> String {
        let numbered = (2..).map(|number| format!("{name} {number}"));
        let mut names = [name.to_owned()].into_iter().chain(numbered);
        let is_free = |name: &String| self.phones.iter().all(|phone| phone.name != *name);
        names.find(is_free).expect("there is always a next number")
    }
}

/// The kind of device that a User-Agent names.
fn device(browser: &str) -> &'static str {
    let mut devices = DEVICES.into_iter();
    let device = devices.find(|device| browser.contains(device));
    device.unwrap_or("Browser")
}

/// What a computer is called whose assistants come in. It says its name itself, so only the usual
/// signs are taken. Without any, it is the kind of device, as for a browser.
pub fn computer(name: &str, browser: &str) -> String {
    let is_usual = |sign: &char| sign.is_alphanumeric() || " -_.".contains(*sign);
    let usual: String = name.chars().filter(is_usual).collect();
    let usual: String = usual.trim().chars().take(LONGEST_NAME).collect();
    let name = match usual.contains(char::is_alphanumeric) {
        true => usual.trim(),
        false => device(browser),
    };
    format!("{name} (AI)")
}

/// Those of a code as somebody has typed it, whatever stands between them.
pub fn digits(typed: &str) -> String {
    typed.chars().filter(char::is_ascii_digit).collect()
}

pub(crate) fn random<const LENGTH: usize>() -> [u8; LENGTH] {
    let mut bytes = [0; LENGTH];
    let filled = SystemRandom::new().fill(&mut bytes);
    filled.expect("the system has random numbers");
    bytes
}

fn hash(token: &str) -> String {
    hex(digest(&SHA256, token.as_bytes()).as_ref())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
