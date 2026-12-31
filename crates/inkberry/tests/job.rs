mod common;

use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output as Ended, Stdio};
use std::time::{Duration, Instant};

use common::request;
use inkberry::job::draw::draw;
use inkberry::job::template::fill;
use inkberry::job::{limit, line, page_surface, run_job};
use inkberry::themes::THEMES;
use inkberry_core::image::{Palette, dither};
use inkberry_core::job::{JobError, JobReply, JobRequest, Output};
use serde::Serialize;
use serde_json::{Map, Value, json};

const RED: u8 = 3;

fn run(request: &JobRequest) -> Result<(JobReply, Vec<u8>), JobError> {
    run_job(Path::new(env!("CARGO_BIN_EXE_inkberry")), request)
}

/// A link to one of `programs/`, in a folder of its own. The files beside it have its name with an
/// ending: `.reply` is what the program answers.
fn program(test: &str, name: &str, reply: &[u8]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    let link = folder.join(name);
    let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs");
    symlink(programs.join(name), &link).unwrap();
    fs::write(beside(&link, "reply"), reply).unwrap();
    link
}

fn beside(link: &Path, ending: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ending}", link.display()))
}

/// The reply of a job, which says that the picture has as many bytes as follow.
fn reply(size: (u32, u32), picture: &[u8]) -> Vec<u8> {
    reply_of_page((0, 1), size, picture)
}

fn reply_of_page(
    (page, pages): (usize, usize),
    (width, height): (u32, u32),
    picture: &[u8],
) -> Vec<u8> {
    let reply = JobReply {
        width,
        height,
        picture_bytes: picture.len() as u32,
        page,
        pages,
        ..empty_reply()
    };
    [message(&Ok::<_, JobError>(reply)), picture.to_vec()].concat()
}

/// There is nothing to show.
fn empty_reply() -> JobReply {
    JobReply {
        width: 0,
        height: 0,
        picture_bytes: 0,
        state: Map::new(),
        items: Map::new(),
        page: 0,
        pages: 1,
        problems: Vec::new(),
    }
}

fn message(content: &impl Serialize) -> Vec<u8> {
    let json = serde_json::to_vec(content).unwrap();
    [&(json.len() as u32).to_le_bytes(), &json[..]].concat()
}

fn labels(line: &[(&str, &str)]) -> Vec<(String, String)> {
    let line = line.iter();
    line.map(|&(button, text)| (button.to_owned(), text.to_owned()))
        .collect()
}

fn nested(depth: usize) -> JobRequest {
    request(&("<div>".repeat(depth) + "deep" + &"</div>".repeat(depth)))
}

#[test]
fn a_job_returns_a_picture() {
    let mut request = request(r#"<p style="color:red;font-size:40px">Red</p>"#);
    let (reply, rgba) = run(&request).unwrap();
    assert_eq!((reply.width, reply.height), (200, 100));
    assert_eq!(rgba.len(), 80_000);

    request.output = Output::Frame;
    let (reply, pixels) = run(&request).unwrap();
    assert_eq!((reply.width, reply.height), (200, 100));
    assert!(pixels == dither(&rgba, 200, Palette::Spectra6).pixels);
    assert!(pixels.contains(&RED));
}

#[test]
fn state_is_kept_and_problems_are_passed_on() {
    let mut request = request("{{ t('lost') }}<p>Hi 😀</p>");
    request.state.insert("n".to_owned(), json!(1));
    let (reply, _) = run(&request).unwrap();
    assert_eq!(reply.state, request.state);
    assert!(reply.items.is_empty());
    let expected = ["missing text: lost", "no character in the font: 😀"];
    assert_eq!(reply.problems, expected);
}

#[test]
fn the_line_takes_the_bottom() {
    for (width, height, page_height) in [(800, 480, 450), (1600, 1200, 1125)] {
        let template = r#"<p style="font-size:9vh;color:red">{{ panel.height }}</p>"#;
        let mut request = request(template);
        (request.surface.width, request.surface.height) = (width, height);
        request.line = labels(&[("A", "Next"), ("B", "Refresh")]);

        let surface = page_surface(&request);
        assert_eq!((surface.width, surface.height), (width, page_height));
        let html = fill(&request, &Value::Null).unwrap().html;
        assert!(html.contains(&format!(">{page_height}<")), "{html}");
        let page = draw(&html, &surface, "en", true).unwrap().rgba;

        let (reply, rgba) = run(&request).unwrap();
        assert_eq!((reply.width, reply.height), (width, height));
        assert_eq!(reply.problems, [""; 0]);
        let (above, below) = rgba.split_at(page.len());
        assert!(above == page, "{width}");
        assert!(below.contains(&0), "{width}");
    }
}

#[test]
fn without_labels_the_page_has_the_whole_panel() {
    let mut request = request("");
    (request.surface.width, request.surface.height) = (800, 480);
    assert_eq!(page_surface(&request), request.surface);
}

#[test]
fn labels_fit_and_are_only_text() {
    let mut request = request("<p>Page</p>");
    (request.surface.width, request.surface.height) = (480, 800);
    let long = "Переключить".repeat(6)[..120].to_owned();
    assert_eq!(long.chars().count(), 60);
    request.line = labels(&[
        ("A", "Next"),
        ("B", "<b>&"),
        ("C", "Hi 😀"),
        ("D", &long),
        ("E", ""),
    ]);
    let (reply, _) = run(&request).unwrap();
    assert_eq!((reply.width, reply.height), (480, 800));
    let expected = ["labels: no character in the font: 😀"];
    assert_eq!(reply.problems, expected);

    let html = line::fill(&request).unwrap();
    assert!(html.contains("&lt;b&gt;&amp;"), "{html}");
    assert!(
        !html.contains(">E<"),
        "an unused button has no name: {html}"
    );
}

/// The part of the line where the mark of old data is, without the border above. `mark` is a line
/// that holds nothing else.
fn at_the_mark(line: &[u8], mark: &[u8], width: usize) -> Vec<u8> {
    let rows = |rgba: &[u8]| -> Vec<Vec<u8>> {
        let rows = rgba.chunks(4 * width).skip(4);
        rows.map(<[u8]>::to_vec).collect()
    };
    let ink = |row: &Vec<u8>| row.chunks(4).position(|pixel| *pixel != row[..4]);
    let start = 4 * rows(mark).iter().filter_map(ink).min().unwrap();
    let parts = rows(line).into_iter().map(|row| row[start..].to_vec());
    parts.collect::<Vec<_>>().concat()
}

#[test]
fn the_line_carries_the_time_of_old_data() {
    let long = labels(&[
        ("A", "Next"),
        ("B", "Switch the view to the hours of the day"),
        ("C", "Переключить на следующую страницу"),
        ("D", "Calendar of the whole family"),
    ]);
    let marks = [
        ("en", false, "Data: 29 Dec 08:15"),
        ("ru", false, "Данные: 29 дек. 08:15"),
        ("en", true, "Data: 29 Dec 8:15\u{202f}AM"),
    ];
    let looks = THEMES
        .iter()
        .flat_map(|theme| marks.map(|mark| (theme.name, mark)));
    for (theme, (lang, twelve_hours, text)) in looks {
        for (width, height) in [(800, 480), (480, 800)] {
            let mut request = request("<p>Page</p>");
            request.theme = theme.to_owned();
            (request.surface.width, request.surface.height) = (width, height);
            request.locale.lang = lang.to_owned();
            request.locale.twelve_hours = twelve_hours;
            request.data_from = Some("2026-12-29T07:15:00Z".parse().unwrap());
            assert_eq!(page_surface(&request).height, height - 30);
            assert!(line::fill(&request).unwrap().contains(text));
            let alone = line::draw(&request).unwrap().rgba;
            let (reply, picture) = run(&request).unwrap();
            assert_eq!((reply.width, reply.height), (width, height));
            assert_eq!(reply.problems, [""; 0]);
            assert!(picture.ends_with(&alone));

            request.line = long.clone();
            assert_eq!(page_surface(&request).height, height - 30);
            assert_eq!(run(&request).unwrap().0.problems, [""; 0]);
            let line = line::draw(&request).unwrap().rgba;
            assert!(line != alone);
            let mark = |line| at_the_mark(line, &alone, width as usize);
            assert!(mark(&line) == mark(&alone), "{theme}, {lang}, {width}");

            request.data_from = None;
            assert!(!line::fill(&request).unwrap().contains("8:15"));
        }
    }
}

#[test]
fn an_empty_page_means_nothing_to_show() {
    let mut request = request("{% if false %}<p>Page</p>{% endif %} \n\t");
    request.state.insert("n".to_owned(), json!(1));
    for line in [labels(&[]), labels(&[("A", "Next")])] {
        for output in [Output::Frame, Output::Rgba] {
            (request.line, request.output) = (line.clone(), output);
            let (reply, picture) = run(&request).unwrap();
            assert_eq!((reply.width, reply.height, reply.picture_bytes), (0, 0, 0));
            assert!(picture.is_empty());
            assert_eq!(reply.state, request.state);
        }
    }
}

#[test]
fn a_reply_says_which_page_it_is() {
    let mut request = request("{{ paged(range(17), 8).page }}");
    for (page, expected) in [(0, 0), (2, 2), (5, 2)] {
        request.page = page;
        let (reply, _) = run(&request).unwrap();
        assert_eq!((reply.page, reply.pages), (expected, 3), "{page}");
    }
}

#[test]
fn an_empty_page_has_no_pages() {
    let mut request = request("{% set rows = paged(range(17), 8).rows %} \n");
    request.page = 1;
    let (reply, _) = run(&request).unwrap();
    assert_eq!((reply.width, reply.height), (0, 0));
    assert_eq!((reply.page, reply.pages), (0, 1));
}

#[test]
fn a_faulty_template_ends_in_its_message() {
    match run(&request("{{ 1|shine }}")) {
        Err(JobError::Failed(message)) => assert!(message.contains("line 1"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn deep_pages_are_drawn_or_refused() {
    let drawn = run(&nested(400));
    assert!(drawn.is_ok(), "{drawn:?}");
    let refused = run(&nested(600));
    assert!(matches!(refused, Err(JobError::Failed(_))), "{refused:?}");
}

#[test]
fn too_much_data_is_too_much_memory() {
    let mut request = request("");
    let data = json!("x".repeat(40 << 20));
    request.data.insert("large".to_owned(), data);
    assert_eq!(run(&request), Err(JobError::TooMuchMemory));
}

#[test]
fn a_program_that_dies_or_sleeps() {
    let died = run_job(Path::new("/usr/bin/false"), &request(""));
    assert_eq!(died, Err(JobError::Crashed));

    let sleepy = program("sleeps", "sleepy.sh", b"");
    let start = Instant::now();
    let slept = run_job(&sleepy, &request(""));
    assert_eq!(slept, Err(JobError::TimedOut));
    let time = start.elapsed();
    let expected = Duration::from_secs(5)..Duration::from_secs(8);
    assert!(expected.contains(&time), "{time:?}");

    let pid = fs::read_to_string(beside(&sleepy, "pid")).unwrap();
    let mut find = Command::new("kill");
    let found = find.args(["-0", pid.trim()]).stderr(Stdio::null()).status();
    assert!(!found.unwrap().success(), "{pid} still runs");
}

#[test]
fn a_complete_reply_ends_the_wait() {
    let answer = reply((200, 100), &[7; 80_000]);
    let sleepy = program("answers", "sleepy.sh", &answer);
    let start = Instant::now();
    let (reply, picture) = run_job(&sleepy, &request("")).unwrap();
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_eq!((reply.width, picture), (200, vec![7; 80_000]));
}

#[test]
fn a_job_learns_nothing_from_its_environment() {
    let sleepy = program("environment", "sleepy.sh", &reply((200, 100), &[7; 80_000]));
    run_job(&sleepy, &request("")).unwrap();
    let variables = fs::read_to_string(beside(&sleepy, "env")).unwrap();
    let of_the_shell = |line: &&str| !["PWD=", "SHLVL=", "_="].iter().any(|v| line.starts_with(v));
    let variables: Vec<_> = variables.lines().filter(of_the_shell).collect();
    assert_eq!(variables, ["TZ=Europe/Berlin"]);
}

#[test]
fn a_false_reply_is_a_crash() {
    let good = reply((200, 100), &[5; 20_000]);
    for (name, reply, expected) in [
        ("good", good.clone(), None),
        (
            "garbage",
            b"no reply at all".to_vec(),
            Some(JobError::Crashed),
        ),
        ("no-reply", message(&"no reply"), Some(JobError::Crashed)),
        ("half", good[..10_000].to_vec(), Some(JobError::Crashed)),
        (
            "size",
            reply((100, 200), &[5; 20_000]),
            Some(JobError::Crashed),
        ),
        (
            "nothing-with-bytes",
            reply((0, 0), &[5; 20_000]),
            Some(JobError::Crashed),
        ),
        ("no-width", reply((0, 100), &[]), Some(JobError::Crashed)),
        ("nothing", reply((0, 0), &[]), None),
        (
            "more",
            reply((200, 100), &[5; 20_001]),
            Some(JobError::Crashed),
        ),
        (
            "less",
            reply((200, 100), &[5; 19_999]),
            Some(JobError::Crashed),
        ),
        (
            "colour",
            reply((200, 100), &[6; 20_000]),
            Some(JobError::Crashed),
        ),
    ] {
        let program = program(&format!("false-{name}"), "reply.sh", &reply);
        let mut request = request("");
        request.output = Output::Frame;
        assert_eq!(run_job(&program, &request).err(), expected, "{name}");
    }
    let rgba = program("false-rgba", "reply.sh", &reply((200, 100), &[7; 79_999]));
    assert_eq!(run_job(&rgba, &request("")), Err(JobError::Crashed));
}

/// Starts the test `name` again in a process of its own and gives what it did there. None: this is
/// that process.
fn again(name: &str) -> Option<Ended> {
    const INSIDE: &str = "INKBERRY_TEST_INSIDE";
    if env::var_os(INSIDE).is_some() {
        return None;
    }
    let mut test = Command::new(env::current_exe().unwrap());
    test.args([name, "--exact", "--nocapture"]).env(INSIDE, "");
    let output = test.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    Some(output)
}

/// A script may have taken over the job, and the main program has no limit of its own. So it takes
/// little memory whatever comes.
#[test]
fn a_long_reply_is_refused_before_it_is_read() {
    if again("a_long_reply_is_refused_before_it_is_read").is_some() {
        return;
    }
    let of = |reply| message(&Ok::<_, JobError>(reply));
    let with_state = |bytes: usize| {
        let mut reply = empty_reply();
        let frame = r#"{"n":""}"#.len();
        let text = "a".repeat(bytes - frame);
        reply.state.insert("n".to_owned(), text.into());
        of(reply)
    };
    // With spaces after the JSON, so that nothing but its length is wrong.
    let with_json = |bytes: usize| {
        let mut json = of(empty_reply()).split_off(4);
        json.resize(bytes, b' ');
        [&(bytes as u32).to_le_bytes(), &json[..]].concat()
    };
    let endless = [&u32::MAX.to_le_bytes()[..], &[b' '; 12 << 20]].concat();
    let large_picture = JobReply {
        picture_bytes: 12 << 20,
        ..empty_reply()
    };
    let large_picture = [of(large_picture), vec![0; 12 << 20]].concat();
    let (good, crashed) = (None, Some(JobError::Crashed));
    let cases = [
        ("most-json", with_json(256 << 10), &good),
        ("long-json", with_json((256 << 10) + 1), &crashed),
        ("endless", endless, &crashed),
        ("most-state", with_state(64 << 10), &good),
        ("large-state", with_state((64 << 10) + 1), &crashed),
        ("large-picture", large_picture, &crashed),
    ];
    let cases = cases.map(|(name, reply, expected)| {
        let program = program(&format!("long-{name}"), "reply.sh", &reply);
        (name, program, expected)
    });
    limit::set(3 << 20);
    for (name, program, expected) in cases {
        let result = run_job(&program, &request(""));
        assert_eq!(result.err(), *expected, "{name}");
    }
    limit::set(usize::MAX);
}

/// They can hold what a person has written.
#[test]
fn the_last_words_of_a_job_are_not_repeated() {
    let Some(output) = again("the_last_words_of_a_job_are_not_repeated") else {
        let died = run_job(&program("last-words", "dies.sh", b""), &request(""));
        assert_eq!(died, Err(JobError::Crashed));
        return;
    };
    let said = [output.stdout, output.stderr].concat();
    assert!(!String::from_utf8_lossy(&said).contains("dentist"));
}

#[test]
fn a_program_that_is_not_there_is_not_started() {
    let missing = run_job(Path::new("/no/such/program"), &request(""));
    let Err(JobError::NotStarted(reason)) = &missing else {
        panic!("{missing:?}")
    };
    assert!(reason.starts_with("/no/such/program: "), "{reason}");
}

#[cfg(all(target_os = "linux", target_arch = "aarch64", feature = "scripts"))]
#[test]
fn a_strangers_script_wants_the_filter() {
    let open = program("open", "open.sh", b"");
    symlink(
        env!("CARGO_BIN_EXE_inkberry"),
        open.with_file_name("inkberry"),
    )
    .unwrap();
    let mut request = request("<p>Page</p>");
    for (is_ours, script, is_drawn) in [
        (true, true, true),
        (false, false, true),
        (false, true, false),
    ] {
        request.plugin.is_ours = is_ours;
        request.plugin.script = script.then(|| "export const run = () => ({})".to_owned());
        assert!(run(&request).is_ok(), "the filter works here");
        let expected = (!is_drawn).then_some(JobError::NotConfined);
        assert_eq!(run_job(&open, &request).err(), expected);
    }
}

#[test]
fn a_reply_with_wrong_pages_is_refused() {
    let crashed = Some(JobError::Crashed);
    for (pages, expected) in [
        ((0, 1), None),
        ((2, 3), None),
        ((0, 0), crashed.clone()),
        ((3, 3), crashed),
    ] {
        for (size, picture) in [((200, 100), &[5; 20_000][..]), ((0, 0), &[])] {
            let reply = reply_of_page(pages, size, picture);
            let program = program("false-pages", "reply.sh", &reply);
            let mut request = request("");
            request.output = Output::Frame;
            let error = run_job(&program, &request).err();
            assert_eq!(error, expected, "{pages:?} {size:?}");
        }
    }
}

#[test]
fn errors_are_explained() {
    for (error, expected) in [
        (JobError::TimedOut, "took longer than 5 s"),
        (JobError::TooMuchMemory, "needed too much memory"),
        (JobError::Crashed, "stopped unexpectedly"),
        (JobError::Failed("no rates".to_owned()), "no rates"),
        (JobError::NotStarted("no memory".to_owned()), "no memory"),
        (
            JobError::NotConfined,
            "cannot be shut in, so its script does not run",
        ),
    ] {
        assert_eq!(error.to_string(), expected);
    }
}
