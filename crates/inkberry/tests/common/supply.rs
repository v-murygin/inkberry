//! Data from the network as the board gets them.

use std::env;
use std::sync::Arc;

use inkberry::fetch::Fetch;
use inkberry::photos::MOST_PIXELS;
use inkberry::run::{self, Supply, Workshop};

pub fn live(fetch: Arc<dyn Fetch>) -> Supply {
    run::live(fetch, workshop())
}

pub fn workshop() -> Workshop {
    Workshop {
        program: env!("CARGO_BIN_EXE_inkberry").into(),
        folder: env::temp_dir(),
        pixels: MOST_PIXELS,
    }
}
