//! What a computer without a panel gets: errors that name what is missing, and no panic.
#![cfg(target_os = "linux")]

use std::path::Path;

use inkberry::hw::{buttons, eeprom, light, wires};
use inkberry_core::panel::known;

#[test]
fn without_a_panel_there_are_errors() {
    let devices = ["/dev/gpiochip0", "/dev/i2c-1"];
    if devices.iter().any(|device| Path::new(device).exists()) {
        eprintln!("not checked: this computer has pins, and tests leave them alone");
        return;
    }
    let description = known().swap_remove(0);
    let pins = &description.pins;
    let no_chip = [
        wires(&description).err(),
        light(pins.light.unwrap()).err(),
        buttons(&pins.buttons, |_, _| {}).err(),
    ];
    for error in no_chip {
        let error = error.unwrap();
        assert!(error.contains("/dev/gpiochip0"), "{error}");
    }
    buttons(&[], |_, _| {}).unwrap();
    let error = eeprom().unwrap_err();
    assert!(error.contains("/dev/i2c-1"), "{error}");
}
