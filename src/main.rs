mod adb;
mod command;
mod config;
mod control;
mod device;
mod doctor;
mod fsutil;
mod monitor;
mod mumu;
mod paths;
mod platform;
mod ui;
mod update;
mod webhook;
use crate::{
    config::AppConfig,
    device::{DeviceBackend, LocalBackend},
    paths::AppPaths,
};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::io::IsTerminal;
const VERSION: &str = env!("CARGO_PKG_VERSION");
