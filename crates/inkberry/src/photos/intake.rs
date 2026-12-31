//! What the short process does that makes a photo from an uploaded file.

use std::io::{self, BufWriter, Read, Write};
use std::process::ExitCode;

use inkberry_core::job::JobError;
use png::{BitDepth, ColorType, Compression, Encoder, EncodingError};
use takumi::prelude::ImageSource;

use super::Refusal;
use crate::job::set_limits;

/// `pages/photo.js` makes photos that are no larger. This fills a panel of 1600×1200, and a process
/// that draws it on a smaller one takes up to 28 MB; with 3 million it would be 36 MB.
pub const MOST_PIXELS: u64 = 2_000_000;
/// What Takumi reads at most.
pub const LONGEST_SIDE: u32 = 8192;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";

/// Exit codes. Rust itself uses 1 and 101.
const NOT_A_PICTURE: u8 = 10;
const TOO_MANY_PIXELS: u8 = 11;
const DAMAGED: u8 = 12;
/// The reason is on stderr.
const FAILED: u8 = 13;
const CARD_FULL: u8 = 14;

/// The hidden command `inkberry take-photo`: reads an upload from stdin and writes a PNG to stdout.
pub fn child() -> ExitCode {
    set_limits();
    let Err(refusal) = convert(io::stdin().lock(), io::stdout().lock()) else {
        return ExitCode::SUCCESS;
    };
    ExitCode::from(match refusal {
        Refusal::NotAPicture => NOT_A_PICTURE,
        Refusal::TooManyPixels => TOO_MANY_PIXELS,
        Refusal::Damaged => DAMAGED,
        Refusal::CardFull => CARD_FULL,
        _ => {
            eprintln!("{refusal}");
            FAILED
        }
    })
}

/// What the exit code of `child` says. None: it did not end by itself.
pub(super) fn refusal(code: Option<i32>, stderr: &[u8]) -> Option<Refusal> {
    Some(match u8::try_from(code?).ok()? {
        NOT_A_PICTURE => Refusal::NotAPicture,
        TOO_MANY_PIXELS => Refusal::TooManyPixels,
        DAMAGED => Refusal::Damaged,
        CARD_FULL => Refusal::CardFull,
        FAILED => {
            let reason = String::from_utf8_lossy(stderr);
            Refusal::Failed(JobError::Failed(reason.trim().to_owned()))
        }
        _ => return None,
    })
}

fn convert(mut upload: impl Read, photo: impl Write) -> Result<(), Refusal> {
    let mut file = Vec::new();
    upload.read_to_end(&mut file).map_err(super::failed)?;
    let (width, height) = size(&file)?;
    if u64::from(width) * u64::from(height) > MOST_PIXELS || width.max(height) > LONGEST_SIDE {
        return Err(Refusal::TooManyPixels);
    }
    // Turns it by EXIF too.
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&file) else {
        return Err(Refusal::Damaged);
    };
    drop(file);
    let mut encoder = Encoder::new(BufWriter::new(photo), picture.width(), picture.height());
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Fast);
    write(encoder, picture.data(), picture.width() as usize).map_err(|error| {
        super::failed(match error {
            EncodingError::IoError(error) => error, // `into` would lose its kind
            error => error.into(),
        })
    })
}

/// Row by row, because a copy without alpha would need much memory. `data` is premultiplied.
fn write(encoder: Encoder<impl Write>, data: &[u8], width: usize) -> Result<(), EncodingError> {
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    let mut row = Vec::with_capacity(3 * width);
    for line in data.chunks_exact(4 * width) {
        row.clear();
        let (pixels, _) = line.as_chunks::<4>();
        for &[r, g, b, alpha] in pixels {
            row.extend([r, g, b].map(|channel| channel.saturating_add(255 - alpha))); // over white
        }
        stream.write_all(&row)?;
    }
    stream.finish()?;
    writer.finish()
}

/// The size that the file claims, before anything is decoded.
pub(super) fn size(file: &[u8]) -> Result<(u32, u32), Refusal> {
    let size = if file.starts_with(PNG) {
        png_size(file)
    } else if file.starts_with(JPEG) {
        jpeg_size(file)
    } else {
        return Err(Refusal::NotAPicture);
    };
    size.filter(|&(width, height)| width > 0 && height > 0)
        .ok_or(Refusal::Damaged)
}

fn png_size(file: &[u8]) -> Option<(u32, u32)> {
    let size = file.get(12..24)?.strip_prefix(b"IHDR")?;
    let (sides, _) = size.as_chunks::<4>();
    Some((u32::from_be_bytes(sides[0]), u32::from_be_bytes(sides[1])))
}

/// None also if the picture does not end: Takumi would draw what is missing in grey.
fn jpeg_size(file: &[u8]) -> Option<(u32, u32)> {
    const SCAN: u8 = 0xda;
    const END: [u8; 2] = [0xff, 0xd9];
    let mut size = None;
    let mut rest = &file[2..];
    loop {
        let &[0xff, marker, ref after @ ..] = rest else {
            return None;
        };
        if marker == 0xff {
            rest = &rest[1..]; // a filler
            continue;
        }
        if marker == SCAN {
            return size.filter(|_| after.windows(2).any(|pair| pair == END));
        }
        let length = usize::from(u16::from_be_bytes(*after.first_chunk()?));
        let segment = after.get(2..length)?;
        // Every start of a frame, but not the tables that lie between their numbers.
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let &[_, h1, h0, w1, w0, ..] = segment else {
                return None;
            };
            let side = |bytes| u32::from(u16::from_be_bytes(bytes));
            if size.replace((side([w1, w0]), side([h1, h0]))).is_some() {
                return None; // two sizes
            }
        }
        rest = &after[length..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_card_is_told_apart() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut upload = Vec::new();
        let mut encoder = Encoder::new(&mut upload, 1, 1);
        encoder.set_color(ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0; 3]).unwrap();
        writer.finish().unwrap();
        assert!(convert(&upload[..], Vec::new()).is_ok());
        assert_eq!(convert(&upload[..], Full), Err(Refusal::CardFull));
    }
}
