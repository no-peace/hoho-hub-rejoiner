use clap::builder::Styles;
use std::{
    io::IsTerminal,
    sync::atomic::{AtomicBool, Ordering},
};

static COLOR_ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorLevel {
    None,
    Ansi16,
    TrueColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Cyan,
    Violet,
    Green,
    Amber,
    Red,
    Muted,
    Bright,
}

pub fn set_color_enabled(enabled: bool) {
    COLOR_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn color_level() -> ColorLevel {
    if !COLOR_ENABLED.load(Ordering::Relaxed)
        || !std::io::stdout().is_terminal()
        || std::env::var_os("NO_COLOR").is_some()
    {
        return ColorLevel::None;
    }

    let colorterm = std::env::var("COLORTERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let term_program = std::env::var("TERM_PROGRAM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let term = std::env::var("TERM")
        .unwrap_or_default()
        .to_ascii_lowercase();

    let truecolor = colorterm.contains("truecolor")
        || colorterm.contains("24bit")
        || std::env::var_os("WT_SESSION").is_some()
        || std::env::var_os("TERMUX_VERSION").is_some()
        || matches!(
            term_program.as_str(),
            "vscode" | "wezterm" | "iterm.app" | "alacritty" | "hyper" | "ghostty" | "warpterminal"
        )
        || term.contains("direct")
        || term.contains("256color");

    if truecolor {
        ColorLevel::TrueColor
    } else {
        ColorLevel::Ansi16
    }
}

pub fn style_fg(tone: Tone, bold: bool, text: &str) -> String {
    match color_level() {
        ColorLevel::None => text.to_owned(),
        ColorLevel::TrueColor => {
            let rgb = match tone {
                Tone::Cyan => "0;229;255",
                Tone::Violet => "138;116;255",
                Tone::Green => "0;230;118",
                Tone::Amber => "255;183;77",
                Tone::Red => "255;82;119",
                Tone::Muted => "130;146;176",
                Tone::Bright => "240;247;255",
            };
            if bold {
                format!("\x1b[1;38;2;{rgb}m{text}\x1b[0m")
            } else {
                format!("\x1b[38;2;{rgb}m{text}\x1b[0m")
            }
        }
        ColorLevel::Ansi16 => {
            let code = match tone {
                Tone::Cyan => "36",
                Tone::Violet => "35",
                Tone::Green => "32",
                Tone::Amber => "33",
                Tone::Red => "31",
                Tone::Muted => "90",
                Tone::Bright => "97",
            };
            if bold {
                format!("\x1b[1;{code}m{text}\x1b[0m")
            } else {
                format!("\x1b[{code}m{text}\x1b[0m")
            }
        }
    }
}

pub fn border_fg(text: &str) -> String {
    match color_level() {
        ColorLevel::None => text.to_owned(),
        ColorLevel::TrueColor => format!("\x1b[38;2;64;78;112m{text}\x1b[0m"),
        ColorLevel::Ansi16 => format!("\x1b[90m{text}\x1b[0m"),
    }
}

pub fn pill(tone: Tone, text: &str) -> String {
    match color_level() {
        ColorLevel::None => format!("[{text}]"),
        ColorLevel::TrueColor => {
            let (fg, bg) = match tone {
                Tone::Cyan => ("0;229;255", "12;40;56"),
                Tone::Violet => ("184;164;255", "34;26;66"),
                Tone::Green => ("0;230;118", "10;46;32"),
                Tone::Amber => ("255;196;77", "54;38;12"),
                Tone::Red => ("255;99;132", "56;18;28"),
                Tone::Muted => ("154;168;194", "28;34;48"),
                Tone::Bright => ("242;248;255", "30;44;66"),
            };
            format!("\x1b[1;38;2;{fg};48;2;{bg}m {text} \x1b[0m")
        }
        ColorLevel::Ansi16 => {
            let code = match tone {
                Tone::Cyan => "1;36",
                Tone::Violet => "1;35",
                Tone::Green => "1;32",
                Tone::Amber => "1;33",
                Tone::Red => "1;31",
                Tone::Muted => "90",
                Tone::Bright => "1;97",
            };
            format!("\x1b[{code}m[{text}]\x1b[0m")
        }
    }
}

pub fn header(name: &str, version: &str) {
    let title = format!("◈ {name}");
    let ver = format!("v{version}");
    let width = (title.chars().count() + ver.chars().count() + 8).clamp(44, 68);
    let inner = width.saturating_sub(2);
    let pad = inner.saturating_sub(title.chars().count() + ver.chars().count() + 4);
    let top = format!("╭{}╮", "─".repeat(inner));
    let bot = format!("╰{}╯", "─".repeat(inner));
    println!("{}", border_fg(&top));
    println!(
        "{}  {}{}{}  {}",
        border_fg("│"),
        style_fg(Tone::Cyan, true, &title),
        " ".repeat(pad),
        style_fg(Tone::Violet, true, &ver),
        border_fg("│")
    );
    println!("{}", border_fg(&bot));
}

pub fn success(message: &str) {
    println!("{} {message}", style_fg(Tone::Green, true, "✓"));
}

pub fn warning(message: &str) {
    println!("{} {message}", style_fg(Tone::Amber, true, "!"));
}

pub fn error(message: &str) {
    eprintln!("{} {message}", style_fg(Tone::Red, true, "✕"));
}

pub fn info(message: &str) {
    println!("{} {message}", style_fg(Tone::Cyan, true, "›"));
}

pub fn clap_styles() -> Styles {
    Styles::styled()
        .header(clap::builder::styling::AnsiColor::Cyan.on_default().bold())
        .usage(clap::builder::styling::AnsiColor::Green.on_default().bold())
        .literal(clap::builder::styling::AnsiColor::Green.on_default())
        .placeholder(clap::builder::styling::AnsiColor::Yellow.on_default())
}
