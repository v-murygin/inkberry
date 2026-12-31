//! The pictures that scripts have fetched. They lie on the card in files without names, so nothing is
//! left of them once nobody needs them, not even after a loss of power.

use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{fmt, process};

use inkberry_core::load::PICTURE;
use ring::digest::{Context, SHA256};
use serde_json::Value;

use crate::photos::{self, Refusal, create};

/// A picture as it came.
pub struct Raw {
    file: File,
    hash: Context,
    pub bytes: u64,
}

/// One that is small enough to be drawn.
#[derive(Clone)]
pub struct Kept {
    /// What stands for it in the data, like `picture:0f3a…`. It says what is in the file: the same
    /// picture has the same name, and another one never has it.
    pub name: String,
    file: Arc<File>,
    pub bytes: u64,
}

impl Raw {
    pub fn new(folder: &Path) -> io::Result<Raw> {
        Ok(Raw {
            file: nameless(folder)?,
            hash: Context::new(&SHA256),
            bytes: 0,
        })
    }

    /// The name of what is in it now.
    pub fn name(&self) -> String {
        let hash = self.hash.clone().finish();
        let digits = hash.as_ref()[..12].iter();
        let digits: String = digits.map(|byte| format!("{byte:02x}")).collect();
        format!("{PICTURE}{digits}")
    }

    /// Has `program` turn it upright and shrink it to so many pixels.
    pub fn shrink(self, program: &Path, folder: &Path, pixels: u64) -> Result<Kept, Refusal> {
        let name = self.name();
        let mut raw = self.file;
        raw.rewind().map_err(photos::failed)?;
        let file = nameless(folder).map_err(photos::failed)?;
        let output = file.try_clone().map_err(photos::failed)?;
        photos::run(
            program,
            &["shrink-picture", &pixels.to_string()],
            raw,
            output,
        )?;
        Ok(Kept {
            name,
            bytes: file.metadata().map_err(photos::failed)?.len(),
            file: Arc::new(file),
        })
    }
}

impl Write for Raw {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.hash.update(&bytes[..written]);
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Kept {
    /// A picture of a sample, which has the name of its file.
    pub fn of(name: &str, content: &[u8], folder: &Path) -> io::Result<Kept> {
        let mut file = nameless(folder)?;
        file.write_all(content)?;
        Ok(Kept {
            name: name.to_owned(),
            file: Arc::new(file),
            bytes: content.len() as u64,
        })
    }

    /// Reads it from the beginning, whoever else reads it too.
    pub fn open(&self) -> impl Read + Send + use<> {
        Reader {
            file: self.file.clone(),
            place: 0,
        }
    }
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl PartialEq for Kept {
    fn eq(&self, other: &Kept) -> bool {
        self.name == other.name
    }
}

struct Reader {
    file: Arc<File>,
    place: u64,
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read_at(buffer, self.place)?;
        self.place += read as u64;
        Ok(read)
    }
}

fn nameless(folder: &Path) -> io::Result<File> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = folder.join(format!("picture-{}-{number}", process::id()));
    let file = create(&path)?;
    fs::remove_file(path)?;
    Ok(file)
}

/// The names of all pictures in some data, each once.
pub fn names(value: &Value) -> Vec<&str> {
    fn collect<'a>(value: &'a Value, names: &mut Vec<&'a str>) {
        match value {
            Value::String(text) if text.starts_with(PICTURE) => names.push(text),
            Value::Array(all) => all.iter().for_each(|its| collect(its, names)),
            Value::Object(all) => all.values().for_each(|its| collect(its, names)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    collect(value, &mut names);
    names.sort_unstable();
    names.dedup();
    names
}
