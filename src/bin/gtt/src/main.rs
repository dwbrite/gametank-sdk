mod action;
mod app;
mod cli_args;
mod commands;
mod component;
mod components;
mod config;
mod export;
mod file;
mod lane;
mod pattern_ops;
mod player;
mod sample_rate;
mod scheme;
mod track_state;
mod tracker;
mod validation;
mod volume_scale;

use clap::Parser;
use cli_args::CommandLineArgs;

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    player::silence_alsa_errors();
    let args = CommandLineArgs::parse();
    let result = app::App::new(args.input)?.run();
    ratatui::restore();
    Ok(result?)
}
