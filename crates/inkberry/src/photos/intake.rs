//! What the short process does that makes a photo from an uploaded file.

use std::borrow::Cow;
use std::io::{self, BufWriter, Cursor, Read, Write};
use std::process::ExitCode;

use inkberry_core::job::JobError;
use jpeg_decoder::{CodingProcess, Decoder as JpegDecoder, PixelFormat};
use png::{BitDepth, ColorType, Compression, Encoder, EncodingError, Info, Transformations};
use takumi::prelude::ImageSource;

use super::Refusal;
use crate::job::confine::{CONFINES, confine};
use crate::job::set_limits;

/// `pages/photo.js` makes photos that are no larger. This fills a panel of 1600×1200, and a process
/// that draws it on a smaller one takes up to 28 MB; with 3 million it would be 36 MB.
pub const MOST_PIXELS: u64 = 2_000_000;
/// What Takumi reads at most.
pub const LONGEST_SIDE: u32 = 8192;
/// Of a progressive JPEG in the memory, in bytes. The rest up to the limit of a process is for its pixels.
const LARGEST_KEPT: usize = 20 << 20;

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
    exit(convert(io::stdin().lock(), io::stdout().lock()))
}

/// The hidden command `inkberry shrink-picture`: the same for a picture from the network, which may
/// have more than so many pixels. Nobody knows who has made it, so the process is shut in.
pub fn child_that_shrinks(pixels: &str) -> ExitCode {
    let is_open = CONFINES && confine().is_err();
    set_limits();
    exit(match pixels.parse() {
        Ok(_) if is_open => Err(Refusal::Failed(JobError::NotConfined)),
        Ok(pixels) => shrink(io::stdin().lock(), pixels, io::stdout().lock()),
        Err(_) => Err(Refusal::NotAPicture),
    })
}

fn exit(result: Result<(), Refusal>) -> ExitCode {
    let Err(refusal) = result else {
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
    write_photo(file, photo)
}

fn shrink(mut picture: impl Read, most: u64, photo: impl Write) -> Result<(), Refusal> {
    let mut file = Vec::new();
    picture.read_to_end(&mut file).map_err(super::failed)?;
    let (width, height) = size(&file)?;
    if u64::from(width) * u64::from(height) > most || width.max(height) > LONGEST_SIDE {
        file = match file.starts_with(JPEG) {
            true => {
                let part = smaller_jpeg(&file, most)?;
                match size(&part)? {
                    (width, height) if u64::from(width) * u64::from(height) > most => {
                        smaller_png(&part, (width, height), most)?
                    }
                    _ => part,
                }
            }
            false => smaller_png(&file, (width, height), most)?,
        };
    }
    write_photo(file, photo)
}

/// A PNG with at most so many pixels, or with an eighth of the width and height, which is the least.
/// The decoder shrinks each block of 8×8 by itself, so the whole picture is never in the memory.
fn smaller_jpeg(file: &[u8], most: u64) -> Result<Vec<u8>, Refusal> {
    let damaged = |_| Refusal::Damaged;
    let mut decoder = JpegDecoder::new(file);
    decoder.read_info().map_err(damaged)?;
    let whole = decoder.info().ok_or(Refusal::Damaged)?;
    let part = |by: u16| (whole.width.div_ceil(by), whole.height.div_ceil(by));
    let fits = |by: &u16| {
        let (width, height) = part(*by);
        let is_short = u32::from(width.max(height)) <= LONGEST_SIDE;
        is_short && u64::from(width) * u64::from(height) <= most
    };
    let (width, height) = part([2, 4].into_iter().find(fits).unwrap_or(8));
    // The parts of such a file refine each other, so the decoder keeps all of them, at the full size.
    let is_progressive = whole.coding_process == CodingProcess::DctProgressive;
    if is_progressive && coefficients(file).ok_or(Refusal::Damaged)? + file.len() > LARGEST_KEPT {
        return Err(Refusal::TooManyPixels);
    }
    let (width, height) = decoder.scale(width, height).map_err(damaged)?;
    let pixels = decoder.decode().map_err(damaged)?;
    let color = match decoder.info().ok_or(Refusal::Damaged)?.pixel_format {
        PixelFormat::L8 => ColorType::Grayscale,
        PixelFormat::RGB24 => ColorType::Rgb,
        PixelFormat::L16 | PixelFormat::CMYK32 => return Err(Refusal::Damaged),
    };
    let mut info = Info::with_size(width.into(), height.into());
    info.color_type = color;
    info.bit_depth = BitDepth::Eight;
    // It says how the camera was held, and `write_photo` turns the picture by it.
    info.exif_metadata = decoder.exif_data().map(|exif| Cow::Owned(exif.to_vec()));
    drop(decoder);
    encode(info, &pixels)
}

fn encode(info: Info, pixels: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut png = Vec::new();
    let encoder = Encoder::with_info(&mut png, info);
    let written = encoder.and_then(|mut encoder| {
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(pixels)?;
        writer.finish()
    });
    written.map_err(|error| super::failed(error.into()))?;
    Ok(png)
}

/// How many bytes the coefficients of a JPEG take: two for each, and for each channel as many as it has
/// pixels.
fn coefficients(file: &[u8]) -> Option<usize> {
    let &[_, h1, h0, w1, w0, _, ref channels @ ..] = jpeg_frame(file)? else {
        return None;
    };
    let (channels, _) = channels.as_chunks::<3>();
    let sampling = |its: &[u8; 3]| (usize::from(its[1] >> 4), usize::from(its[1] & 15));
    let across = channels.iter().map(|its| sampling(its).0).max()?;
    let down = channels.iter().map(|its| sampling(its).1).max()?;
    let blocks = |side: [u8; 2], most: usize| {
        usize::from(u16::from_be_bytes(side)).div_ceil((8 * most).max(1))
    };
    let units = blocks([w1, w0], across) * blocks([h1, h0], down);
    let each = channels.iter().map(|its| sampling(its).0 * sampling(its).1);
    Some(2 * 64 * units * each.sum::<usize>())
}

/// The same, with the mean of the pixels that become one, row by row.
fn smaller_png(file: &[u8], size: (u32, u32), most: u64) -> Result<Vec<u8>, Refusal> {
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|_| Refusal::Damaged)?;
    if reader.info().interlaced {
        return Err(Refusal::TooManyPixels); // its rows do not come in their order
    }
    let (width, height) = (size.0 as usize, size.1 as usize);
    let part = (most as f64 / (width as f64 * height as f64))
        .sqrt()
        .min(f64::from(LONGEST_SIDE) / width.max(height) as f64)
        .min(1.0);
    let smaller = |side: usize| ((side as f64 * part) as usize).max(1);
    let (columns, rows) = (smaller(width), smaller(height));
    let samples = reader.output_color_type().0.samples();
    let exif = reader.info().exif_metadata.clone();
    let mut sums = vec![[0_u32; 4]; columns];
    let mut pixels = Vec::with_capacity(3 * columns * rows);
    for y in 0..height {
        let row = reader.next_row().map_err(|_| Refusal::Damaged)?;
        let row = row.ok_or(Refusal::Damaged)?;
        for (x, pixel) in row.data().chunks_exact(samples).enumerate().take(width) {
            let (color, alpha) = match *pixel {
                [grey] => ([grey; 3], 255),
                [grey, alpha] => ([grey; 3], alpha),
                [r, g, b] => ([r, g, b], 255),
                [r, g, b, alpha] => ([r, g, b], alpha),
                _ => return Err(Refusal::Damaged),
            };
            let sum = &mut sums[x * columns / width];
            for (sum, channel) in sum.iter_mut().zip(color) {
                let alpha = u32::from(alpha);
                *sum += (u32::from(channel) * alpha + 255 * (255 - alpha)) / 255; // over white
            }
            sum[3] += 1;
        }
        if (y + 1) * rows / height > y * rows / height {
            pixels.extend(sums.iter().flat_map(|&[r, g, b, count]| {
                [r, g, b].map(|channel| (channel / count.max(1)) as u8)
            }));
            sums.fill([0; 4]);
        }
    }
    let mut info = Info::with_size(columns as u32, rows as u32);
    info.color_type = ColorType::Rgb;
    info.bit_depth = BitDepth::Eight;
    info.exif_metadata = exif;
    encode(info, &pixels)
}

fn write_photo(file: Vec<u8>, photo: impl Write) -> Result<(), Refusal> {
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

/// Whether the file begins like one of a kind that can be drawn.
pub(crate) fn is_picture(start: &[u8]) -> bool {
    start.starts_with(PNG) || start.starts_with(JPEG)
}

/// The size that the file claims, before anything is decoded.
pub(crate) fn size(file: &[u8]) -> Result<(u32, u32), Refusal> {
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

fn jpeg_size(file: &[u8]) -> Option<(u32, u32)> {
    let &[_, h1, h0, w1, w0, ..] = jpeg_frame(file)? else {
        return None;
    };
    let side = |bytes| u32::from(u16::from_be_bytes(bytes));
    Some((side([w1, w0]), side([h1, h0])))
}

/// What the start of its frame says: the size and the channels. None also if the picture does not end:
/// Takumi would draw what is missing in grey.
fn jpeg_frame(file: &[u8]) -> Option<&[u8]> {
    const SCAN: u8 = 0xda;
    const END: [u8; 2] = [0xff, 0xd9];
    let mut frame = None;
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
            return frame.filter(|_| after.windows(2).any(|pair| pair == END));
        }
        let length = usize::from(u16::from_be_bytes(*after.first_chunk()?));
        let segment = after.get(2..length)?;
        // Every start of a frame, but not the tables that lie between their numbers.
        let is_frame = matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if is_frame && frame.replace(segment).is_some() {
            return None; // two sizes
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
