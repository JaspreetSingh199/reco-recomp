use recoil_graphics_core::{validate_selection, BackendConfig, BackendKind, PROVIDERS};
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let requested = env::args().nth(1).unwrap_or_else(|| "status".to_owned());

    if requested == "status" {
        println!("Recoil graphics providers");
        for item in PROVIDERS {
            println!("- {}: {:?} — {}", item.kind, item.availability, item.note);
        }
        println!("default configuration:");
        println!("{}", serde_json::to_string_pretty(&BackendConfig::default()).expect("serializing defaults"));
        return ExitCode::SUCCESS;
    }

    let kind = match requested.parse::<BackendKind>() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    match validate_selection(kind) {
        Ok(()) => {
            println!("Provider {kind} is available in the current build.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Provider {kind} is not available: {error}");
            ExitCode::FAILURE
        }
    }
}
