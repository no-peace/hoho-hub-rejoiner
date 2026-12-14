use clap::builder::Styles;
use std::{
    io::IsTerminal,
    sync::atomic::{AtomicBool, Ordering},
};
static COLOR_ENABLED: AtomicBool = AtomicBool::new(true);
pub fn set_color_enabled(enabled: bool) {
    COLOR_ENABLED.store(enabled, Ordering::Relaxed);
}
fn paint(code: &str, value: &str) -> String {
    if COLOR_ENABLED.load(Ordering::Relaxed)
        && std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
    {
        format!("\x1b[{code}m{value}\x1b[0m")
    } else {
        value.to_owned()
    }
}
pub fn header(name: &str, version: &str) {
    println!("{}", paint("1;36", &format!("{name}  v{version}")));
    println!(
        "{}",
        paint("90", "────────────────────────────────────────")
    );
}
pub fn success(message: &str) {
    println!("{} {message}", paint("32", "✓"));
}
pub fn warning(message: &str) {
    println!("{} {message}", paint("33", "!"));
}
pub fn error(message: &str) {
    eprintln!("{} {message}", paint("31", "✗"));
}
pub fn info(message: &str) {
    println!("{} {message}", paint("36", "›"));
}
pub fn clap_styles() -> Styles {
    Styles::styled()
        .header(clap::builder::styling::AnsiColor::Cyan.on_default().bold())
        .usage(clap::builder::styling::AnsiColor::Green.on_default().bold())
        .literal(clap::builder::styling::AnsiColor::Green.on_default())
        .placeholder(clap::builder::styling::AnsiColor::Yellow.on_default())
}
