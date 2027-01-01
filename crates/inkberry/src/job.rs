//! Makes one picture in a short process of its own, so that no plugin can hang the program or fill
//! the memory.

pub mod confine;
pub mod draw;
pub mod limit;
pub mod line;
pub mod load;
#[cfg(feature = "python")]
mod python;
pub mod script;
pub mod summary;
pub mod template;

use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Child, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use inkberry_core::Map;
use inkberry_core::i18n::{Locale, first_weekday};
use inkberry_core::image::{Look, Palette, dither, dither_photo};
use inkberry_core::job::{JobError, JobReply, JobRequest, Output, Surface};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::plugins::{cut, is_own};
use confine::{CONFINES, confine};

pub const TIME_LIMIT: Duration = Duration::from_secs(5);
/// A stop for runaway plugins, not a target.
pub const MEMORY_LIMIT: usize = 32 << 20;
/// The most bytes of JSON in a reply, and of its state alone.
const LARGEST_REPLY: usize = 256 << 10;
const LARGEST_STATE: usize = 64 << 10;
/// The log gets each of them.
const MOST_PROBLEMS: usize = 100;
/// So many letters of a message are more than any page shows.
const LONGEST_MESSAGE: usize = 1000;
/// Rust's own message about a refused allocation is the first of a process that ends by it.
const MOST_LAST_WORDS: u64 = 64 << 10;
/// What Takumi needs for the deepest page that it accepts.
const STACK: usize = 8 << 20;

type Picture = (JobReply, Vec<u8>);

/// What a page shows with `<img src="photo">`. The whole page is then reduced like a photo.
pub struct Photo {
    pub file: Box<dyn Read + Send>,
    pub look: Look,
}

/// All pictures that a page shows besides those in its template.
pub struct Shown {
    pub look: Look,
    /// For `<img src="photo">`.
    pub photo: Option<Box<dyn Read + Send>>,
    pub pictures: Vec<Fetched>,
}

/// One from the network. What it covers is reduced like a photo, and all around it like a page.
pub struct Fetched {
    /// What stands for it in `<img src>`.
    pub name: String,
    pub bytes: u64,
    pub file: Box<dyn Read + Send>,
}

/// Follows the request; then come the pictures, and last the photo.
#[derive(Serialize, Deserialize)]
struct Following {
    look: Look,
    /// Their names and sizes.
    pictures: Vec<(String, u64)>,
    has_photo: bool,
}

/// Has `program` make the picture. The reply comes with the bytes of the picture: one palette
/// index per pixel for `Output::Frame`, RGBA for `Output::Rgba`.
pub fn run_job(program: &Path, request: &JobRequest) -> Result<Picture, JobError> {
    run(program, request, None)
}

/// Like `run_job`, for a page with a photo.
pub fn run_job_with(
    program: &Path,
    request: &JobRequest,
    Photo { file, look }: Photo,
) -> Result<Picture, JobError> {
    let shown = Shown {
        look,
        photo: Some(file),
        pictures: Vec::new(),
    };
    run(program, request, Some(shown))
}

pub fn run(
    program: &Path,
    request: &JobRequest,
    shown: Option<Shown>,
) -> Result<Picture, JobError> {
    let mut input = message(request);
    let what = if shown.is_some() { "photo-job" } else { "job" };
    let mut files = Vec::new();
    if let Some(Shown {
        look,
        photo,
        pictures,
    }) = shown
    {
        let names = pictures.iter().map(|its| (its.name.clone(), its.bytes));
        input.extend(message(&Following {
            look,
            pictures: names.collect(),
            has_photo: photo.is_some(),
        }));
        files.extend(pictures.into_iter().map(|its| its.file).chain(photo));
    }
    let write = move |mut stdin: ChildStdin| {
        stdin.write_all(&input)?;
        // From the files into the pipe, so that they take no memory here.
        for mut file in files {
            io::copy(&mut file, &mut stdin)?;
        }
        Ok(())
    };
    let largest_picture = picture_size(request);
    let read = move |output| read_reply(output, largest_picture);
    let picture = ask(program, what, &request.locale.time_zone, write, read)??;
    match fits(&picture, request) {
        true => Ok(picture),
        false => Err(JobError::Crashed),
    }
}

/// Starts `program` with the hidden command `what`, writes the request and reads the reply. `read`
/// fails if what came is no reply; then the last words of the process say why it has ended.
fn ask<T: Send + 'static>(
    program: &Path,
    what: &str,
    time_zone: &str,
    write: impl FnOnce(ChildStdin) -> io::Result<()> + Send + 'static,
    read_reply: impl FnOnce(ChildStdout) -> io::Result<T> + Send + 'static,
) -> Result<T, JobError> {
    let mut job = start(program, what, time_zone)
        .map_err(|error| JobError::NotStarted(format!("{}: {error}", program.display())))?;
    let stdin = job.stdin.take().expect("stdin is piped");
    let stdout = job.stdout.take().expect("stdout is piped");
    let stderr = job.stderr.take().expect("stderr is piped");

    let (sender, receiver) = mpsc::channel();
    // An error here is no failure: the job may have ended early, and its reply says why.
    thread::spawn(move || write(stdin));
    thread::spawn(move || {
        let _ = sender.send(read_reply(stdout)); // after the time limit nobody waits for it
    });
    let stderr = thread::spawn(move || read(stderr));
    let reply = receiver.recv_timeout(TIME_LIMIT);
    let _ = job.kill(); // an error means that it has ended already
    let _ = job.wait();

    let reply = reply.map_err(|_| JobError::TimedOut)?;
    reply.map_err(|_| cause_of_death(&stderr.join().unwrap_or_default()))
}

fn start(program: &Path, what: &str, time_zone: &str) -> io::Result<Child> {
    let mut command = Command::new(program);
    command
        .arg(what)
        .env_clear()
        .env("TZ", time_zone) // the local time of a script
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    spawn(&mut command)
}

pub(crate) fn spawn(command: &mut Command) -> io::Result<Child> {
    // On macOS a program that starts at the same moment would inherit the pipes and hold them open.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    command.spawn()
}

/// Held while a process makes a picture, so that there is never a second one beside it.
pub fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The program that is running. On Linux this stays right when an update replaces the file.
pub fn own_program() -> PathBuf {
    if cfg!(target_os = "linux") {
        PathBuf::from("/proc/self/exe")
    } else {
        std::env::current_exe().expect("the system knows the running program")
    }
}

/// The hidden command `inkberry job`: reads a request from stdin and writes the reply to stdout.
/// `with_pictures` is for `inkberry photo-job`: `Following` and the files follow the request.
pub fn child(with_pictures: bool) -> ExitCode {
    let is_open = CONFINES && confine().is_err();
    set_limits();
    let work = move || {
        let failed = |error| JobError::Failed(format!("request: {error}"));
        let input = &mut io::stdin().lock();
        let request: JobRequest = read_message(input, usize::MAX).map_err(failed)?;
        if is_open && !request.plugin.is_ours && request.plugin.script.is_some() {
            return Err(JobError::NotConfined);
        }
        let files = with_pictures.then(|| read_files(input));
        make(request, files.transpose().map_err(failed)?)
    };
    let mut result = thread::Builder::new()
        .stack_size(STACK)
        .spawn(work)
        .expect("a thread starts")
        .join()
        .unwrap_or(Err(JobError::Crashed));
    if result.is_err() && limit::hit() {
        result = Err(JobError::TooMuchMemory);
    }
    match write_reply(io::stdout().lock(), result) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// For the short processes.
pub(crate) fn set_limits() {
    // The parent stops the job after TIME_LIMIT. This is for a job whose parent was killed.
    thread::spawn(|| {
        thread::sleep(2 * TIME_LIMIT);
        process::exit(1);
    });
    limit::set(MEMORY_LIMIT);
}

/// What `Shown` becomes in the process.
struct Files {
    look: Look,
    images: draw::Files,
}

fn read_files(input: &mut impl Read) -> io::Result<Files> {
    let Following {
        look,
        pictures,
        has_photo,
    } = read_message(input, usize::MAX)?;
    let mut images = draw::Files::default();
    for (name, bytes) in pictures {
        let length = u32::try_from(bytes).map_err(|_| ErrorKind::FileTooLarge)?;
        let file = read_exactly(input, length, usize::MAX)?;
        images.pictures.push((name, file));
    }
    if has_photo {
        let mut file = Vec::new();
        input.read_to_end(&mut file)?;
        images.photo = Some(file);
    }
    Ok(Files { look, images })
}

fn make(mut request: JobRequest, files: Option<Files>) -> Result<Picture, JobError> {
    let (mut view, mut items) = (Value::Null, Map::new());
    if let Some(source) = request.plugin.script.take() {
        let result = script::run(&source, &request)?;
        (view, request.state, items) = (result.view, result.state, result.items);
    }
    let failed = |text: String| JobError::Failed(cut(&text, LONGEST_MESSAGE));
    let filled = template::fill(&request, &view).map_err(failed)?;
    let mut problems = filled.problems;
    let (mut width, mut height, mut picture) = (0, 0, Vec::new());
    let (mut page, mut pages) = (0, 1);
    // A page of white space means that there is nothing to show.
    if !filled.html.trim().is_empty() {
        let (look, images) = files.map(|its| (its.look, its.images)).unzip();
        let images = images.unwrap_or_default();
        let has_photo = images.photo.is_some();
        let drawn = draw_panel(&filled.html, &request, images).map_err(failed)?;
        problems.extend(drawn.problems);
        (page, pages) = (filled.page, filled.pages);
        (width, height) = (request.surface.width, request.surface.height);
        picture = match request.output {
            Output::Frame => {
                let palette = request.surface.palette;
                match look {
                    Some(look) if has_photo => {
                        dither_photo(&drawn.rgba, width, palette, &look).pixels
                    }
                    Some(look) if !drawn.covered.is_empty() => {
                        let like_photo = dither_photo(&drawn.rgba, width, palette, &look).pixels;
                        let mut pixels = dither(&drawn.rgba, width, palette).pixels;
                        // The line at the bottom is not in `covered`.
                        for ((pixel, photo), covered) in
                            pixels.iter_mut().zip(like_photo).zip(&drawn.covered)
                        {
                            if *covered {
                                *pixel = photo;
                            }
                        }
                        pixels
                    }
                    _ => dither(&drawn.rgba, width, palette).pixels,
                }
            }
            Output::Rgba => drawn.rgba,
        };
    }
    problems.truncate(MOST_PROBLEMS);
    let reply = JobReply {
        width,
        height,
        picture_bytes: picture.len() as u32,
        state: request.state,
        items,
        page,
        pages,
        problems,
    };
    // The parent would refuse it without a word.
    if size(&reply.state) > LARGEST_STATE {
        return Err(failed("`state` has more than 64 KB".to_owned()));
    }
    if size(&Ok::<_, JobError>(&reply)) > LARGEST_REPLY {
        return Err(failed(
            "`state` and `items` have more than 256 KB".to_owned(),
        ));
    }
    Ok((reply, picture))
}

/// Draws the page and the line below it.
fn draw_panel(
    html: &str,
    request: &JobRequest,
    images: draw::Files,
) -> Result<draw::Picture, String> {
    let surface = page_surface(request);
    let mut picture = draw::draw_files(html, &surface, request.page_lang(), request.check, images)?;
    if has_line(request) {
        let line = line::draw(request).map_err(|error| format!("labels: {error}"))?;
        picture.rgba.reserve_exact(line.rgba.len()); // or it would double a large page
        picture.rgba.extend(line.rgba);
        let problems = line.problems.iter();
        let problems = problems.map(|problem| format!("labels: {problem}"));
        picture.problems.extend(problems);
    }
    Ok(picture)
}

/// Whether Home and the notices have a page of their own, `small.html`, because the letters of the
/// normal one would be too small here. Upright it needs less width, but also height.
fn is_small(request: &JobRequest) -> bool {
    let Surface { width, height, .. } = request.surface;
    is_own(&request.plugin.id) && width < if height < 480 { 400 } else { 320 }
}

/// With labels, with the time of old data, or with both. Home and the notices have none on a small
/// panel, on which nobody could read it.
fn has_line(request: &JobRequest) -> bool {
    !is_small(request) && (!request.line.is_empty() || request.data_from.is_some())
}

/// The part of the panel that belongs to the plugin: all of it but the line.
pub fn page_surface(request: &JobRequest) -> Surface {
    if !has_line(request) {
        return request.surface;
    }
    Surface {
        height: request.surface.height - line::surface(request).height,
        ..request.surface
    }
}

/// What templates and scripts see as `panel`: its size and colours, and what `of_panel` gives.
fn panel(request: &JobRequest) -> Value {
    let surface = page_surface(request);
    let mut panel = of_panel(&request.locale, request.page_lang());
    panel["width"] = surface.width.into();
    panel["height"] = surface.height.into();
    panel["color"] = (surface.palette != Palette::Mono).into();
    panel
}

/// The settings of the panel that every plugin may read. What a plugin has of its own, like units,
/// comes before that of the panel. Never put a link of a calendar here, or anything of another plugin.
fn of_panel(locale: &Locale, page_lang: &str) -> Value {
    json!({
        "language": locale.lang,
        "page_language": page_lang,
        "units": units(locale),
        "clock": if locale.twelve_hours { 12 } else { 24 },
        "place": locale.place,
        "region": locale.region,
        "time_zone": locale.time_zone,
        "first_weekday": first_weekday(locale.region.as_deref()).to_monday_one_offset(),
    })
}

pub(crate) fn units(locale: &Locale) -> &'static str {
    if locale.imperial {
        "imperial"
    } else {
        "metric"
    }
}

/// The length as a little-endian u32, then the JSON.
fn message(content: &impl Serialize) -> Vec<u8> {
    let json = serde_json::to_vec(content).expect("plain data always becomes JSON");
    [&(json.len() as u32).to_le_bytes(), &json[..]].concat()
}

fn size(content: &impl Serialize) -> usize {
    message(content).len() - size_of::<u32>()
}

/// A length of more than `most` bytes is an error, before anything of it is read.
fn read_message<T: DeserializeOwned>(input: &mut impl Read, most: usize) -> io::Result<T> {
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let json = read_exactly(input, u32::from_le_bytes(length), most)?;
    Ok(serde_json::from_slice(&json)?)
}

/// Takes memory for what arrives, not for what the length promises.
fn read_exactly(input: &mut impl Read, length: u32, most: usize) -> io::Result<Vec<u8>> {
    if length as usize > most {
        return Err(ErrorKind::FileTooLarge.into());
    }
    let mut bytes = Vec::new();
    input.take(length.into()).read_to_end(&mut bytes)?;
    if bytes.len() == length as usize {
        Ok(bytes)
    } else {
        Err(ErrorKind::UnexpectedEof.into())
    }
}

fn write_reply(mut output: impl Write, result: Result<Picture, JobError>) -> io::Result<()> {
    let (reply, picture) = result.map_or_else(
        |error| (Err(error), Vec::new()),
        |(reply, picture)| (Ok(reply), picture),
    );
    output.write_all(&message(&reply))?;
    output.write_all(&picture)?;
    output.flush()
}

/// Reads no further than the reply goes, because a complete one decides, whatever the job does next.
/// `most` is the size of the largest picture.
fn read_reply(mut output: impl Read, most: usize) -> io::Result<Result<Picture, JobError>> {
    let reply: Result<JobReply, JobError> = read_message(&mut output, LARGEST_REPLY)?;
    Ok(match reply {
        Ok(mut reply) => {
            reply.problems.truncate(MOST_PROBLEMS);
            let picture = read_exactly(&mut output, reply.picture_bytes, most)?;
            Ok((reply, picture))
        }
        Err(error) => Err(error),
    })
}

/// Whether the picture is the one asked for, or none at all, and its page is one of `pages`. A script
/// may have taken over the job through a hole in its engine, so the reply is not trusted.
fn fits((reply, picture): &Picture, request: &JobRequest) -> bool {
    let Surface {
        width,
        height,
        palette,
    } = request.surface;
    if reply.page >= reply.pages || size(&reply.state) > LARGEST_STATE {
        return false;
    }
    if (reply.width, reply.height) == (0, 0) {
        return picture.is_empty();
    }
    let colors = palette.colors().len();
    (reply.width, reply.height) == (width, height)
        && picture.len() == picture_size(request)
        && match request.output {
            Output::Frame => picture.iter().all(|&i| usize::from(i) < colors),
            Output::Rgba => true,
        }
}

/// The bytes of a picture for `request`.
fn picture_size(request: &JobRequest) -> usize {
    let pixels = request.surface.width as usize * request.surface.height as usize;
    match request.output {
        Output::Frame => pixels,
        Output::Rgba => 4 * pixels,
    }
}

/// Rust reports a refused allocation on stderr before it aborts. Nothing of it is repeated: a
/// message can quote what a person has written.
pub(crate) fn cause_of_death(stderr: &[u8]) -> JobError {
    if String::from_utf8_lossy(stderr).contains("memory allocation of") {
        return JobError::TooMuchMemory;
    }
    JobError::Crashed
}

/// Reads the last words of a process; what an error cuts short is judged by its content.
pub(crate) fn read(pipe: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = pipe.take(MOST_LAST_WORDS).read_to_end(&mut bytes);
    bytes
}
