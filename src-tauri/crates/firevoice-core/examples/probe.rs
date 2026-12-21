//! Print what FireVoice sees of this computer, as JSON: `cargo run -p firevoice-core --example probe`.
//! Add a mode (`auto`, `low`, `balanced`, `performance`) to choose the performance mode for the profile.

use std::time::Instant;

use firevoice_core::{hardware, profile};

fn main() {
    let mode = match std::env::args().nth(1).as_deref() {
        Some("low") => profile::Mode::LowResource,
        Some("balanced") => profile::Mode::Balanced,
        Some("performance") => profile::Mode::Performance,
        _ => profile::Mode::Auto,
    };
    let started = Instant::now();
    let report = hardware::detect();
    let took = started.elapsed();
    let profile = profile::build(&report, &profile::EngineSupport::CURRENT, mode, None);
    println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "hardware": report, "profile": profile })).unwrap());
    eprintln!("detected in {:.0} ms", took.as_secs_f64() * 1000.0);
}
