//! The only code that touches pins: the wires of a panel, its light, its buttons and its EEPROM.
//!
//! It gives errors and never panics, because a panel in the middle of a refresh still needs its
//! closing operations.

use std::fmt::Display;
use std::io::{self, Write};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gpiocdev::line::{Bias, EdgeDetection, EdgeKind, Value};
use gpiocdev::request::Builder;
use gpiocdev::{Chip, Request};
use i2cdev::core::I2CDevice;
use i2cdev::linux::{LinuxI2CDevice, LinuxI2CError};
use inkberry_core::panel::{Button, Chips, Description, Family, Pins};
use spidev::{SpiModeFlags, Spidev, SpidevOptions};

use crate::board::pin_in_use;
use crate::display::{SendCommand, Wires};

const CHIP: &str = "/dev/gpiochip0";
const SPI: &str = "/dev/spidev0.0";
const I2C: &str = "/dev/i2c-1";
/// The address of the EEPROM on an Inky board.
const EEPROM: u16 = 0x50;
/// So many bytes the driver for SPI takes at once.
const PIECE: usize = 4096;
/// From the supply of a panel to its first reset. It stays on: a panel that sleeps needs nearly
/// nothing.
const SUPPLY: Duration = Duration::from_millis(20);
const DEBOUNCE: Duration = Duration::from_millis(10);
/// The pause after buttons that could not be read.
const RETRY: Duration = Duration::from_secs(1);

pub fn eeprom() -> Result<[u8; 29], String> {
    let mut bytes = [0; 29];
    let mut read = || {
        let mut device = LinuxI2CDevice::new(I2C, EEPROM)?;
        device.write(&[0, 0])?; // where to read
        device.read(&mut bytes)
    };
    read().map_err(|error: LinuxI2CError| format!("the EEPROM of the panel, {I2C}: {error}"))?;
    Ok(bytes)
}

/// Requests the pins. The panel is neither reset nor sent anything yet.
pub fn wires(description: &Description) -> Result<Wires, String> {
    let &Pins {
        cs,
        second_cs,
        dc,
        reset,
        busy,
        power,
        spi_hz,
        ..
    } = &description.pins;
    // A wire that nothing drives says that the panel is ready.
    let (is_busy, idle) = match description.family {
        Family::Uc => (Value::Inactive, Bias::PullUp),
        Family::Ssd => (Value::Active, Bias::PullDown),
    };
    let selects: Vec<_> = [cs].into_iter().chain(second_cs).collect();
    let high: Vec<_> = selects.iter().copied().chain([reset]).collect();
    let mut lines = builder();
    lines
        .with_lines(&high)
        .as_output(Value::Active)
        .with_bias(Bias::Disabled)
        .with_line(dc)
        .as_output(Value::Inactive)
        .with_bias(Bias::Disabled)
        .with_line(busy)
        .as_input()
        .with_bias(idle);
    if let Some(power) = power {
        lines.with_line(power).as_output(Value::Active);
    }
    let others = [dc, busy].into_iter().chain(power);
    let pins: Vec<_> = high.iter().copied().chain(others).collect();
    let lines = Arc::new(request(&mut lines, &pins)?);
    if power.is_some() {
        thread::sleep(SUPPLY);
    }
    let send = sender(lines.clone(), spi(spi_hz)?, selects, dc);
    let resets = lines.clone();
    Ok(Wires {
        reset: Box::new(move |held| set(&resets, reset, !held)),
        send,
        busy: Box::new(move || {
            let value = lines.value(busy).map_err(|error| explain(CHIP, error))?;
            Ok(value == is_busy)
        }),
        sleep: Box::new(thread::sleep),
    })
}

/// Whether nothing else has the pins of a panel. It only asks the kernel and requests none of them,
/// so nothing changes on the wires.
pub fn are_free(pins: &Pins) -> Result<(), String> {
    Spidev::open(SPI).map_err(|error| explain(SPI, error))?;
    Chip::from_path(CHIP).map_err(|error| explain(CHIP, error))?;
    let wires = [pins.cs, pins.dc, pins.reset, pins.busy];
    let others = [pins.second_cs, pins.power, pins.light];
    let buttons = pins.buttons.iter().map(|button| button.pin);
    let all = wires.into_iter().chain(others.into_iter().flatten());
    let all: Vec<_> = all.chain(buttons).collect();
    in_use(&all).map_or(Ok(()), Err)
}

fn sender(lines: Arc<Request>, mut spi: Spidev, selects: Vec<u32>, dc: u32) -> SendCommand {
    Box::new(move |to, command, data| {
        let chosen = match to {
            Chips::First => &selects[..1],
            Chips::Second => &selects[1..],
            Chips::Both => &selects[..],
        };
        let select = |high| {
            let set = chosen.iter().map(|&cs| set(&lines, cs, high));
            set.fold(Ok(()), Result::and)
        };
        let mut write = |bytes: &[u8]| spi.write_all(bytes).map_err(|error| explain(SPI, error));
        let mut transfer = || {
            select(false)?;
            set(&lines, dc, false)?;
            write(&[command])?;
            set(&lines, dc, true)?;
            data.chunks(PIECE).try_for_each(&mut write)
        };
        // Also after a failure, or the panel would take the next command for more data.
        transfer().and(select(true)).and(set(&lines, dc, false))
    })
}

fn spi(hz: u32) -> Result<Spidev, String> {
    let options = SpidevOptions::new()
        .mode(SpiModeFlags::SPI_MODE_0)
        .bits_per_word(8)
        .max_speed_hz(hz)
        .build();
    let mut spi = Spidev::open(SPI).map_err(|error| explain(SPI, error))?;
    let configured = spi.configure(&options);
    configured.map_err(|error| explain(SPI, error))?;
    Ok(spi)
}

/// A light that fails is no reason to stop.
pub fn light(pin: u32) -> Result<Box<dyn FnMut(bool) + Send>, String> {
    let mut line = builder();
    line.with_line(pin).as_output(Value::Inactive);
    let line = request(&mut line, &[pin])?;
    Ok(Box::new(move |on| drop(set(&line, pin, on))))
}

/// Sends place and direction, true for down, from a thread of its own.
pub fn buttons(
    buttons: &[Button],
    send: impl Fn(usize, bool) + Send + 'static,
) -> Result<(), String> {
    if buttons.is_empty() {
        return Ok(());
    }
    let pins: Vec<_> = buttons.iter().map(|button| button.pin).collect();
    let mut lines = builder();
    lines
        .with_lines(&pins)
        .as_input()
        .as_active_low()
        .with_bias(Bias::PullUp)
        .with_debounce_period(DEBOUNCE)
        .with_edge_detection(EdgeDetection::BothEdges);
    let lines = request(&mut lines, &pins)?;
    let listen = move || {
        loop {
            match lines.read_edge_event() {
                Ok(event) => {
                    if let Some(place) = pins.iter().position(|pin| *pin == event.offset) {
                        send(place, event.kind == EdgeKind::Rising);
                    }
                }
                Err(error) => {
                    let _ = writeln!(io::stderr(), "buttons: {error}"); // the terminal may be gone
                    thread::sleep(RETRY);
                }
            }
        }
    };
    let thread = thread::Builder::new().spawn(listen);
    thread.map(drop).map_err(|error| explain("buttons", error))
}

fn builder() -> Builder {
    let mut builder = Request::builder();
    builder.on_chip(CHIP).with_consumer("inkberry");
    builder
}

/// `pins` are those of the builder, to say which one is in use.
fn request(builder: &mut Builder, pins: &[u32]) -> Result<Request, String> {
    let request = builder.request();
    request.map_err(|error| in_use(pins).unwrap_or_else(|| explain(CHIP, error)))
}

fn in_use(pins: &[u32]) -> Option<String> {
    let chip = Chip::from_path(CHIP).ok()?;
    let mut lines = pins.iter().filter_map(|&pin| chip.line_info(pin).ok());
    let line = lines.find(|line| line.used)?;
    Some(pin_in_use(line.offset, &line.consumer))
}

fn set(lines: &Request, pin: u32, high: bool) -> Result<(), String> {
    let value = if high { Value::Active } else { Value::Inactive };
    let result = lines.set_value(pin, value);
    result.map_err(|error| explain(CHIP, error))
}

fn explain(device: &str, error: impl Display) -> String {
    format!("{device}: {error}")
}
