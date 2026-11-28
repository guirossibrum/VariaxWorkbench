// Desktop unit tests live in the library test harness.
#![cfg(not(test))]

#[path = "../src/gui.rs"]
mod editor;
mod launcher;

pub(crate) use launcher::{APP_VERSION, BUILD_NUMBER};

fn main() -> eframe::Result {
    launcher::launch(std::env::args().skip(1))
}
