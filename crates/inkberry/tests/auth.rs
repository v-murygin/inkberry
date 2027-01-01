use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use inkberry::store::Store;
use inkberry::web::auth::{Ask, Auth, Denied, Phone, Valid, computer};
use jiff::civil::{Date, date};

const TODAY: Option<Date> = Some(date(2026, 12, 29));
const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_1 like Mac OS X) Safari/604.1";
const ANDROID: &str = "Mozilla/5.0 (Linux; Android 16; K) Chrome/140.0.0.0 Mobile Safari/537.36";
const MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15";
const WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0.0.0";

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn minutes(minutes: u64) -> Duration {
    seconds(60 * minutes)
}

fn from(last: u8) -> IpAddr {
    IpAddr::from([192, 168, 1, last])
}

fn auth() -> Auth {
    Auth::new(Vec::new())
}

/// Signs in from the first address.
fn try_code(auth: &mut Auth, digits: &str, now: Duration) -> Result<String, Denied> {
    auth.sign_in(digits, from(1), IPHONE, None, now, TODAY)
}

/// Signs a new phone in and gives its token.
fn sign_in(auth: &mut Auth, browser: &str, old: Option<&str>) -> String {
    let code = auth.code(minutes(0), true, false);
    let token = auth.sign_in(&code, from(1), browser, old, minutes(0), TODAY);
    token.expect("the code is new")
}

/// Another code of the same length.
fn wrong(code: &str) -> String {
    let code: u32 = code.parse().unwrap();
    format!("{:08}", (code + 1) % 100_000_000)
}

fn names(auth: &Auth) -> Vec<&str> {
    auth.phones().iter().map(|phone| &*phone.name).collect()
}

#[test]
fn a_code_works_once() {
    let mut auth = auth();
    assert_eq!(
        try_code(&mut auth, "00000000", minutes(0)),
        Err(Denied::Over)
    );

    let code = auth.code(minutes(0), true, false);
    assert_eq!(code.len(), 8);
    assert!(code.bytes().all(|digit| digit.is_ascii_digit()), "{code}");
    try_code(&mut auth, &code, minutes(1)).unwrap();
    assert_eq!(try_code(&mut auth, &code, minutes(1)), Err(Denied::Over));

    let used = code;
    let code = auth.code(minutes(2), false, false);
    assert_ne!(code, used, "a redraw shows a used code");
    let typed = format!(" {} {}", &code[..4], &code[4..]);
    try_code(&mut auth, &typed, minutes(3)).unwrap();

    let code = auth.code(minutes(10), true, false);
    let late = minutes(20);
    assert_eq!(try_code(&mut auth, &code, late), Err(Denied::Over));
    let next = auth.code(late, false, false);
    assert_ne!(next, code, "a redraw shows a code that is too old");
    assert_eq!(auth.code(minutes(21), false, false), next);
    assert_eq!(try_code(&mut auth, &code, minutes(21)), Err(Denied::Wrong));
    try_code(&mut auth, &next, late + minutes(10) - seconds(1)).unwrap();

    let code = auth.code(minutes(40), true, true);
    assert_eq!(auth.code(minutes(90), false, true), code);
    try_code(&mut auth, &code, minutes(100)).unwrap();
}

#[test]
fn a_page_knows_whether_a_code_counts() {
    let valid = |on_panel, until| Some(Valid { on_panel, until });
    let mut auth = auth();
    assert_eq!(auth.valid(minutes(0), from(1)), None);

    let code = auth.code(minutes(1), true, false);
    let end = Some(minutes(11));
    assert_eq!(auth.valid(minutes(1), from(1)), valid(false, end));
    auth.on_panel(true);
    assert_eq!(auth.valid(minutes(10), from(1)), valid(true, end));
    assert_eq!(auth.valid(minutes(11), from(1)), None);
    try_code(&mut auth, &code, minutes(2)).unwrap();
    assert_eq!(auth.valid(minutes(2), from(1)), None);

    auth.code(minutes(40), true, true);
    let shown = auth.valid(minutes(90), from(1)).unwrap();
    assert_eq!(shown.until, None);
}

#[test]
fn without_a_panel_there_is_no_code() {
    let mut auth = auth();
    let token = sign_in(&mut auth, IPHONE, None);
    let mut auth = auth.without_panel();
    assert!(auth.phone(&token, TODAY).is_some());
    let code = auth.code(seconds(0), true, true);
    auth.on_panel(true);
    assert_eq!(auth.valid(seconds(0), from(1)), None);
    assert_eq!(try_code(&mut auth, &code, seconds(0)), Err(Denied::Over));
}

#[test]
fn a_code_ends_with_its_picture() {
    let mut auth = auth();
    for (lasts, over) in [(true, true), (false, false)] {
        let code = auth.code(minutes(0), true, lasts);
        auth.on_panel(true);
        auth.on_panel(false);
        let answer = try_code(&mut auth, &code, minutes(1));
        assert_eq!(answer == Err(Denied::Over), over, "{answer:?}");
    }
}

#[test]
fn a_code_cannot_be_guessed() {
    let mut auth = auth();
    let now = minutes(0);
    let guess = |auth: &mut Auth, code: &str, last| {
        auth.sign_in(&wrong(code), from(last), IPHONE, None, now, TODAY)
    };

    let code = auth.code(now, true, false);
    for _ in 0..4 {
        assert_eq!(guess(&mut auth, &code, 1), Err(Denied::Wrong));
    }
    assert_eq!(guess(&mut auth, &code, 1), Err(Denied::Over));
    assert_eq!(try_code(&mut auth, &code, now), Err(Denied::Over));
    assert_eq!(auth.code(now, false, false), code);
    auth.sign_in(&code, from(2), IPHONE, None, now, TODAY)
        .unwrap();

    let code = auth.code(now, true, false);
    for number in 0..20 {
        assert!(guess(&mut auth, &code, number / 4).is_err());
    }
    let answer = auth.sign_in(&code, from(9), IPHONE, None, now, TODAY);
    assert_eq!(answer, Err(Denied::Over));

    let next = auth.code(now, false, false);
    assert_ne!(next, code, "a redraw shows a code that has been guessed at");
    try_code(&mut auth, &next, now).unwrap();
}

#[test]
fn strangers_cannot_wear_the_panel_out() {
    let mut auth = auth();
    let mut drawn = Vec::new();
    for minute in 0..60 {
        if auth.ask(minutes(minute), from(1), false) == Ask::New {
            auth.code(minutes(minute), true, false);
            drawn.push(minute);
        }
    }
    assert_eq!(drawn, [0, 1, 3, 7, 15, 31]);
    let later = minutes(60);
    let answer = auth.ask(later, from(2), false);
    assert_eq!(answer, Ask::Wait(minutes(3)), "another address");
    assert_eq!(auth.ask(later, from(1), true), Ask::New);

    let code = auth.code(later, true, false);
    let answer = auth.ask(later, from(1), true);
    assert_eq!(answer, Ask::New, "the picture is not there yet");
    auth.on_panel(true);
    for signed_in in [false, true] {
        assert_eq!(auth.ask(later, from(1), signed_in), Ask::Shown);
    }
    for _ in 0..5 {
        try_code(&mut auth, &wrong(&code), later).unwrap_err();
    }
    assert_eq!(auth.ask(later, from(1), false), Ask::Wait(minutes(3)));
    assert_eq!(auth.ask(later, from(1), true), Ask::New);
    assert_eq!(auth.ask(later, from(2), false), Ask::Shown);

    let answer = auth.sign_in(&code, from(2), IPHONE, None, later, TODAY);
    answer.unwrap();
    assert_eq!(auth.ask(later, from(1), false), Ask::New);
    assert_eq!(auth.ask(later, from(1), false), Ask::Wait(minutes(1)));

    let next_day = minutes(24 * 60);
    let mut times = 0;
    for minute in 0..24 * 60 {
        let now = next_day + minutes(minute);
        times += usize::from(auth.ask(now, from(1), false) == Ask::New);
    }
    assert!((24..=30).contains(&times), "{times} times in a day");
}

#[test]
fn phones_are_kept() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("auth-phones");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    let store = Store::open(&folder).unwrap();
    let mut auth = auth();
    let token = sign_in(&mut auth, IPHONE, None);
    store.save_phones(auth.phones()).unwrap();
    let text = fs::read_to_string(folder.join("phones.json")).unwrap();
    assert!(!text.contains(&token), "{text}");

    let (phones, problems) = store.phones();
    assert_eq!((&*phones, &*problems), (auth.phones(), &[][..]));
    let mut auth = Auth::new(phones);
    let (phone, changed) = auth.phone(&token, TODAY).unwrap();
    assert_eq!((phone.since, phone.seen, changed), (TODAY, TODAY, false));
    let tomorrow = TODAY.map(|today| today.tomorrow().unwrap());
    let (phone, changed) = auth.phone(&token, tomorrow).unwrap();
    assert_eq!((phone.since, phone.seen, changed), (TODAY, tomorrow, true));
    let (phone, changed) = auth.phone(&token, None).unwrap();
    assert_eq!((phone.seen, changed), (tomorrow, false), "no clock");
    for stranger in ["", &phone.hash, &token[1..]] {
        assert_eq!(auth.phone(stranger, TODAY), None);
    }
}

#[test]
fn a_new_phone_takes_the_place_of_an_old_one() {
    let mut auth = auth();
    let mut tokens: Vec<_> = (0..20).map(|_| sign_in(&mut auth, ANDROID, None)).collect();
    let tomorrow = TODAY.map(|today| today.tomorrow().unwrap());
    for (number, token) in tokens.iter().enumerate() {
        if number != 7 {
            auth.phone(token, tomorrow).unwrap();
        }
    }
    tokens.push(sign_in(&mut auth, ANDROID, None));
    assert_eq!(auth.phones().len(), 20);
    let gone = tokens
        .iter()
        .map(|token| auth.phone(token, TODAY).is_none());
    assert_eq!(
        gone.collect::<Vec<_>>().iter().position(|gone| *gone),
        Some(7)
    );

    let again = sign_in(&mut auth, ANDROID, Some(&tokens[3]));
    assert_eq!(auth.phones().len(), 20);
    assert_eq!(auth.phone(&tokens[3], TODAY), None);

    let ids = |auth: &Auth| -> Vec<u32> { auth.phones().iter().map(|phone| phone.id).collect() };
    let (phone, _) = auth.phone(&again, TODAY).unwrap();
    let mut different = ids(&auth);
    different.sort();
    different.dedup();
    assert_eq!(different.len(), 20);
    auth.remove(different[0]);
    assert_eq!(auth.phones().len(), 19);
    assert!(!ids(&auth).contains(&different[0]));
    auth.remove_others(phone.id);
    assert_eq!(auth.phones(), [phone]);
}

#[test]
fn phones_have_names() {
    let mut auth = auth();
    for browser in [IPHONE, ANDROID, MAC, WINDOWS, IPHONE, IPHONE] {
        sign_in(&mut auth, browser, None);
    }
    let expected = [
        "iPhone", "Android", "Mac", "Windows", "iPhone 2", "iPhone 3",
    ];
    assert_eq!(names(&auth), expected);

    let second: Vec<Phone> = auth.phones().to_vec();
    auth.remove(second[4].id);
    sign_in(&mut auth, IPHONE, None);
    assert_eq!(names(&auth)[5], "iPhone 2");

    sign_in(&mut auth, &"<script>".repeat(1250), None);
    sign_in(&mut auth, "", None);
    assert_eq!(names(&auth)[6..], ["Browser", "Browser 2"]);

    for _ in 0..2 {
        let code = auth.code(minutes(0), true, false);
        let token = auth.let_in(&code, from(1), "mac-mini (AI)", None, minutes(0), TODAY);
        token.unwrap();
    }
    assert_eq!(names(&auth)[8..], ["mac-mini (AI)", "mac-mini (AI) 2"]);
}

#[test]
fn a_computer_says_its_name_itself() {
    let long = "a".repeat(60);
    let cut = format!("{} (AI)", "a".repeat(40));
    for (name, expected) in [
        ("mac-mini", "mac-mini (AI)"),
        (" Anna's Mac_2.local ", "Annas Mac_2.local (AI)"),
        ("кухня", "кухня (AI)"),
        ("<b onclick=\"x()\">&amp;", "b onclickxamp (AI)"),
        ("a\u{202e}\n\u{0}b", "ab (AI)"),
        (&long, &cut),
        ("", "Mac (AI)"),
        ("-._ \u{1f600}", "Mac (AI)"),
    ] {
        assert_eq!(computer(name, MAC), expected, "{name:?}");
    }
    assert_eq!(computer("", "curl/8"), "Browser (AI)");
}
