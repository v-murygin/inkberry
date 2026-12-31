//! Reads the one file of a form in the format `multipart/form-data`, out of a stream.

use std::io::{self, ErrorKind, Read};

use crate::plugins::tidy;

/// Of the lines before a field, in bytes.
const LONGEST_HEAD: usize = 8 * 1024;
const PIECE: usize = 16 * 1024;

pub struct Part<R> {
    /// What the browser calls the file, without a path.
    pub name: String,
    body: R,
    /// What stands before each field and behind the last one.
    mark: Vec<u8>,
    /// What has come and is not given on yet.
    ahead: Vec<u8>,
}

impl<R: Read> Part<R> {
    /// The file in the field `field`. None: no file was chosen.
    pub fn first(body: R, content_type: &str, field: &str) -> io::Result<Option<Part<R>>> {
        let mark = boundary(content_type).ok_or(ErrorKind::InvalidData)?;
        let mut part = Part {
            name: String::new(),
            body,
            mark: format!("\r\n--{mark}").into_bytes(),
            ahead: b"\r\n".to_vec(), // so the first mark is like the others
        };
        loop {
            io::copy(&mut part, &mut io::sink())?;
            let Some(head) = part.head()? else {
                return Ok(None);
            };
            let of = |name| disposition(&head).find(|(its, _)| *its == name);
            let Some((_, file)) = of("filename") else {
                continue;
            };
            if of("name").is_some_and(|(_, name)| name == field) {
                part.name = own_name(file);
                return Ok((!file.is_empty()).then_some(part));
            }
        }
    }

    /// The lines behind the mark at which it stands. None: it was the last one.
    fn head(&mut self) -> io::Result<Option<String>> {
        let start = self.mark.len();
        loop {
            let head = self.ahead.get(start..).unwrap_or_default();
            let head = &head[..head.len().min(LONGEST_HEAD)];
            if head.starts_with(b"--") {
                return Ok(None);
            }
            if let Some(end) = find(head, b"\r\n\r\n") {
                let text = String::from_utf8_lossy(&head[..end]).into_owned();
                self.ahead.drain(..start + end + 4);
                return Ok(Some(text));
            }
            if head.len() == LONGEST_HEAD {
                return Err(ErrorKind::InvalidData.into());
            }
            self.wait()?;
        }
    }

    fn wait(&mut self) -> io::Result<()> {
        let length = self.ahead.len();
        self.ahead.resize(length + PIECE, 0);
        let read = self.body.read(&mut self.ahead[length..]);
        self.ahead.truncate(length + *read.as_ref().unwrap_or(&0));
        match read? {
            0 => Err(ErrorKind::UnexpectedEof.into()),
            _ => Ok(()),
        }
    }
}

/// The content of the file. An error if its end never comes.
impl<R: Read> Read for Part<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            let is_sure = match find(&self.ahead, &self.mark) {
                Some(0) => return Ok(0),
                Some(end) => end,
                // The last bytes may be the start of the mark.
                None => self.ahead.len().saturating_sub(self.mark.len() - 1),
            };
            if is_sure > 0 {
                let length = is_sure.min(into.len());
                into[..length].copy_from_slice(&self.ahead[..length]);
                self.ahead.drain(..length);
                return Ok(length);
            }
            self.wait()?;
        }
    }
}

fn find(text: &[u8], part: &[u8]) -> Option<usize> {
    text.windows(part.len()).position(|its| its == part)
}

fn boundary(content_type: &str) -> Option<&str> {
    let (kind, rest) = content_type.split_once(';')?;
    let (_, word) = rest.split_once("boundary=")?;
    let word = match word.strip_prefix('"') {
        Some(word) => word.split('"').next()?,
        None => word.split(';').next()?.trim(),
    };
    let is_form = kind.trim().eq_ignore_ascii_case("multipart/form-data");
    (is_form && !word.is_empty()).then_some(word)
}

/// The names and values of `Content-Disposition: form-data; name="archive"; filename="rates.zip"`.
fn disposition(head: &str) -> impl Iterator<Item = (&str, &str)> {
    let is_it = |line: &&str| {
        let name = line.split(':').next().unwrap_or_default();
        name.trim().eq_ignore_ascii_case("content-disposition")
    };
    let mut rest = head.lines().find(is_it).unwrap_or_default();
    std::iter::from_fn(move || {
        let (before, after) = rest.split_once("=\"")?;
        let mut last = ' ';
        let end = after.find(|letter| {
            let is_end = letter == '"' && last != '\\';
            last = letter;
            is_end
        })?;
        rest = &after[end + 1..];
        let name = before.rsplit([';', ' ']).next()?;
        Some((name, &after[..end]))
    })
}

/// Browsers write quotes and line breaks in their own ways, and old ones send the whole path.
fn own_name(sent: &str) -> String {
    let sent = sent.replace("\\\"", "\"").replace("%22", "\"");
    let sent = sent.replace("%0D", "\r").replace("%0A", "\n");
    let name = sent.rsplit(['/', '\\']).next();
    name.and_then(tidy).unwrap_or_default()
}
