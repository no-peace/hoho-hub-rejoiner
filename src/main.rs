#[cfg(windows)]
mod adb;
mod command;
mod config;
mod control;
#[cfg(windows)]
mod credentials;
mod device;
mod doctor;
mod fsutil;
#[cfg(windows)]
mod login_state;
mod monitor;
#[cfg(windows)]
mod mumu;
mod paths;
mod platform;
mod process;
mod ui;
mod update;
mod webhook;
mod cli;
mod commands;

fn main() {
    if let Err(error) = cli::run() {
        ui::error(&format!("{error:#}"));
        std::process::exit(1);
    }
}
