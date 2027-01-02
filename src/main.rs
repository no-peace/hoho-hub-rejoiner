mod adb;
mod cli;
mod command;
mod commands;
mod config;
mod control;
mod device;
mod doctor;
mod fsutil;
#[cfg(windows)]
mod ldplayer;
mod login_state;
mod monitor;
#[cfg(windows)]
mod mumu;
mod ocr;
mod paths;
mod platform;
mod process;
mod roblox_api;
mod roblox_logcat;
mod tui;
mod ui;
mod uninstall;
mod update;
mod webhook;

fn main() {
    install_broken_pipe_hook();
    if let Err(error) = cli::run() {
        ui::error(&format!("{error:#}"));
        std::process::exit(1);
    }
}

fn install_broken_pipe_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied());
        if message.is_some_and(is_broken_pipe_message) {
            std::process::exit(0);
        }
        default_hook(info);
    }));
}

fn is_broken_pipe_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("failed printing to stdout")
        && (lower.contains("broken pipe")
            || lower.contains("os error 32")
            || lower.contains("pipe is being closed")
            || lower.contains("os error 232"))
}

#[cfg(test)]
mod tests {
    use super::is_broken_pipe_message;

    #[test]
    fn recognizes_stdout_broken_pipe_panics() {
        assert!(is_broken_pipe_message(
            "failed printing to stdout: Broken pipe (os error 32)"
        ));
        assert!(is_broken_pipe_message(
            "failed printing to stdout: The pipe is being closed. (os error 232)"
        ));
        assert!(!is_broken_pipe_message(
            "index out of bounds: the len is 0 but the index is 1"
        ));
    }
}
