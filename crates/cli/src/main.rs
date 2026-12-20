//! The `halation` command line.

mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};
use commands::{DevelopArgs, FilmArgs, InfoArgs, ProfileCommand, StocksArgs, SynthArgs};

/// Develop raw photos and run them through a physical film model.
#[derive(Parser)]
#[command(name = "halation", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Develop a raw file to a scene-linear image. Write .exr to keep the highlights.
    Develop(DevelopArgs),
    /// Run an image or raw file through a film stock to make a print.
    Film(FilmArgs),
    /// List the built-in film stocks, or print one as TOML.
    Stocks(StocksArgs),
    /// Make or inspect camera profiles.
    #[command(subcommand)]
    Profile(ProfileCommand),
    /// Write the synthetic test scene.
    Synth(SynthArgs),
    /// Show what is in a raw file.
    Info(InfoArgs),
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Develop(a) => commands::develop(a),
        Command::Film(a) => commands::film(a),
        Command::Stocks(a) => commands::stocks(a),
        Command::Profile(c) => commands::profile(c),
        Command::Synth(a) => commands::synth(a),
        Command::Info(a) => commands::info(a),
    }
}
