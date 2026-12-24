use crate::ui::{self, ColorLevel, Tone};
use anyhow::{bail, Result};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{self, IsTerminal, Write},
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub detail: Option<String>,
    pub badge: Option<(String, Tone)>,
    pub hotkey: Option<char>,
    pub disabled: bool,
}

impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            badge: None,
            hotkey: None,
            disabled: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        let value = detail.into();
        if !value.is_empty() {
            self.detail = Some(value);
        }
        self
    }

    pub fn badge(mut self, text: impl Into<String>, tone: Tone) -> Self {
        let value = text.into();
        if !value.is_empty() {
            self.badge = Some((value, tone));
        }
        self
    }

    pub fn hotkey(mut self, key: char) -> Self {
        self.hotkey = Some(key);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Clone, Debug)]
pub struct MenuSpec {
    pub title: String,
    pub subtitle: Option<String>,
    pub version: String,
    pub status_chips: Vec<(String, Tone)>,
    pub banner: Option<(Tone, String)>,
    pub summary_lines: Vec<String>,
    pub items: Vec<MenuItem>,
    pub initial_selection: usize,
    pub footer_hint: String,
}

impl MenuSpec {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            version: version.into(),
            status_chips: Vec::new(),
            banner: None,
            summary_lines: Vec::new(),
            items: Vec::new(),
            initial_selection: 0,
            footer_hint: "↑↓ Move · Enter Select · Esc Back · Hotkeys Active".into(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        let value = subtitle.into();
        if !value.is_empty() {
            self.subtitle = Some(value);
        }
        self
    }

    pub fn chip(mut self, text: impl Into<String>, tone: Tone) -> Self {
        let value = text.into();
        if !value.is_empty() {
            self.status_chips.push((value, tone));
        }
        self
    }

    pub fn banner(mut self, banner: Option<(Tone, String)>) -> Self {
        self.banner = banner;
        self
    }

    pub fn summary(mut self, line: impl Into<String>) -> Self {
        self.summary_lines.push(line.into());
        self
    }

    pub fn item(mut self, item: MenuItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn initial_selection(mut self, index: usize) -> Self {
        self.initial_selection = index;
        self
    }

    pub fn footer(mut self, hint: impl Into<String>) -> Self {
        self.footer_hint = hint.into();
        self
    }
}

pub fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub fn select(spec: &MenuSpec) -> Result<Option<usize>> {
    if spec.items.is_empty() {
        return Ok(None);
    }
    if !is_interactive() {
        return fallback_select(spec);
    }

    let mut guard = match TerminalGuard::enter() {
        Ok(guard) => guard,
        Err(_) => return fallback_select(spec),
    };

    let mut selected = first_selectable(&spec.items, spec.initial_selection);
    let mut scroll_top: usize = 0;
    let (mut cols, mut rows) = terminal::size().unwrap_or((80, 24));

    loop {
        if let Ok((live_cols, live_rows)) = terminal::size() {
            if live_cols > 0 && live_rows > 0 {
                cols = live_cols;
                rows = live_rows;
            }
        }
        let frame = render_frame(
            spec,
            selected,
            &mut scroll_top,
            cols,
            rows,
            ui::color_level(),
        );
        guard.draw(&frame)?;

        match event::read()? {
            Event::Resize(new_cols, new_rows) => {
                if new_cols > 0 && new_rows > 0 {
                    cols = new_cols;
                    rows = new_rows;
                }
                continue;
            }
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
                {
                    return Ok(None);
                }

                match key.code {
                    KeyCode::Up => {
                        selected = prev_selectable(&spec.items, selected);
                    }
                    KeyCode::Down => {
                        selected = next_selectable(&spec.items, selected);
                    }
                    KeyCode::Home => {
                        selected = first_selectable(&spec.items, 0);
                    }
                    KeyCode::End => {
                        selected = last_selectable(&spec.items);
                    }
                    KeyCode::PageUp => {
                        for _ in 0..5 {
                            selected = prev_selectable(&spec.items, selected);
                        }
                    }
                    KeyCode::PageDown => {
                        for _ in 0..5 {
                            selected = next_selectable(&spec.items, selected);
                        }
                    }
                    KeyCode::Enter | KeyCode::Right => {
                        if let Some(item) = spec.items.get(selected) {
                            if !item.disabled {
                                return Ok(Some(selected));
                            }
                        }
                    }
                    KeyCode::Esc | KeyCode::Left | KeyCode::Backspace => {
                        return Ok(None);
                    }
                    KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        if let Some(hit) = find_hotkey(&spec.items, ch) {
                            return Ok(Some(hit));
                        }
                        if matches!(ch, 'k' | 'K') {
                            selected = prev_selectable(&spec.items, selected);
                        } else if matches!(ch, 'j' | 'J') {
                            selected = next_selectable(&spec.items, selected);
                        } else if ch == ' ' {
                            if let Some(item) = spec.items.get(selected) {
                                if !item.disabled {
                                    return Ok(Some(selected));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[allow(dead_code)]
pub fn pause_for_enter(message: &str) {
    if !is_interactive() {
        return;
    }
    println!();
    print!(
        "  {} {}",
        ui::style_fg(Tone::Cyan, true, "▸"),
        ui::style_fg(Tone::Muted, false, message)
    );
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
}

struct TerminalGuard {
    active: bool,
}

impl TerminalGuard {
    fn enter() -> Result<Self> {
        let mut stdout = io::stdout();
        terminal::enable_raw_mode()?;
        if let Err(error) = execute!(stdout, EnterAlternateScreen, Hide) {
            let _ = terminal::disable_raw_mode();
            return Err(error.into());
        }
        Ok(Self { active: true })
    }

    fn draw(&mut self, frame: &str) -> io::Result<()> {
        let mut stdout = io::stdout();
        // Synchronized Output (\x1b[?2026h / l) eliminates flicker in Windows Terminal & Termux.
        write!(stdout, "\x1b[?2026h\x1b[2J\x1b[H{frame}\x1b[?2026l")?;
        stdout.flush()
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.active {
            let mut stdout = io::stdout();
            let _ = write!(stdout, "\x1b[0m\x1b[?2026l");
            let _ = execute!(stdout, Show, LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
            let _ = stdout.flush();
            self.active = false;
        }
    }
}

fn fallback_select(spec: &MenuSpec) -> Result<Option<usize>> {
    println!();
    ui::header(&spec.title, &spec.version);
    if let Some((tone, msg)) = &spec.banner {
        match tone {
            Tone::Green => ui::success(msg),
            Tone::Amber => ui::warning(msg),
            Tone::Red => ui::error(msg),
            _ => ui::info(msg),
        }
    }
    for line in &spec.summary_lines {
        println!("  {line}");
    }
    if !spec.summary_lines.is_empty() {
        println!();
    }
    for (idx, item) in spec.items.iter().enumerate() {
        let key_tag = item
            .hotkey
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| (idx + 1).to_string());
        let badge = item
            .badge
            .as_ref()
            .map(|(text, _)| format!(" [{text}]"))
            .unwrap_or_default();
        let disabled = if item.disabled { " (disabled)" } else { "" };
        println!("  {key_tag}. {}{badge}{disabled}", item.label);
    }
    println!();
    print!("Choose an option (blank to cancel): ");
    io::stdout().flush()?;
    let mut input = String::new();
    if io::stdin().read_line(&mut input)? == 0 {
        bail!("Input ended before selection was completed.");
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() == 1 {
        if let Some(ch) = trimmed.chars().next() {
            if let Some(hit) = find_hotkey(&spec.items, ch) {
                return Ok(Some(hit));
            }
        }
    }
    if let Ok(number) = trimmed.parse::<usize>() {
        if let Some(idx) = number.checked_sub(1) {
            if let Some(item) = spec.items.get(idx) {
                if !item.disabled {
                    return Ok(Some(idx));
                }
            }
        }
    }
    Ok(None)
}

fn first_selectable(items: &[MenuItem], preferred: usize) -> usize {
    if let Some(item) = items.get(preferred) {
        if !item.disabled {
            return preferred;
        }
    }
    items.iter().position(|item| !item.disabled).unwrap_or(0)
}

fn last_selectable(items: &[MenuItem]) -> usize {
    items
        .iter()
        .rposition(|item| !item.disabled)
        .unwrap_or(items.len().saturating_sub(1))
}

fn next_selectable(items: &[MenuItem], current: usize) -> usize {
    if items.is_empty() {
        return 0;
    }
    for step in 1..=items.len() {
        let candidate = (current + step) % items.len();
        if !items[candidate].disabled {
            return candidate;
        }
    }
    current.min(items.len().saturating_sub(1))
}

fn prev_selectable(items: &[MenuItem], current: usize) -> usize {
    if items.is_empty() {
        return 0;
    }
    for step in 1..=items.len() {
        let candidate = (current + items.len() - step) % items.len();
        if !items[candidate].disabled {
            return candidate;
        }
    }
    current.min(items.len().saturating_sub(1))
}

fn find_hotkey(items: &[MenuItem], ch: char) -> Option<usize> {
    let target = ch.to_ascii_lowercase();
    items.iter().position(|item| {
        !item.disabled
            && item
                .hotkey
                .is_some_and(|k| k.to_ascii_lowercase() == target)
    })
}

fn compute_viewport(
    total_items: usize,
    selected: usize,
    scroll_top: &mut usize,
    max_visible: usize,
) -> (usize, usize) {
    let visible = max_visible.max(1).min(total_items.max(1));
    if selected < *scroll_top {
        *scroll_top = selected;
    } else if selected >= *scroll_top + visible {
        *scroll_top = selected + 1 - visible;
    }
    if *scroll_top + visible > total_items {
        *scroll_top = total_items.saturating_sub(visible);
    }
    let end = (*scroll_top + visible).min(total_items);
    (*scroll_top, end)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars == 1 {
        return "…".to_owned();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn box_width(cols: u16) -> usize {
    usize::from(cols).max(20)
}

fn fg_code(level: ColorLevel, tone: Tone, bold: bool) -> &'static str {
    match level {
        ColorLevel::None => "",
        ColorLevel::TrueColor => match (tone, bold) {
            (Tone::Cyan, true) => "\x1b[1;38;2;0;229;255m",
            (Tone::Cyan, false) => "\x1b[38;2;0;229;255m",
            (Tone::Violet, true) => "\x1b[1;38;2;156;136;255m",
            (Tone::Violet, false) => "\x1b[38;2;156;136;255m",
            (Tone::Green, true) => "\x1b[1;38;2;0;230;118m",
            (Tone::Green, false) => "\x1b[38;2;0;230;118m",
            (Tone::Amber, true) => "\x1b[1;38;2;255;196;77m",
            (Tone::Amber, false) => "\x1b[38;2;255;196;77m",
            (Tone::Red, true) => "\x1b[1;38;2;255;92;128m",
            (Tone::Red, false) => "\x1b[38;2;255;92;128m",
            (Tone::Muted, true) => "\x1b[1;38;2;130;146;176m",
            (Tone::Muted, false) => "\x1b[38;2;130;146;176m",
            (Tone::Bright, true) => "\x1b[1;38;2;242;248;255m",
            (Tone::Bright, false) => "\x1b[38;2;224;234;248m",
        },
        ColorLevel::Ansi16 => match (tone, bold) {
            (Tone::Cyan, true) => "\x1b[1;36m",
            (Tone::Cyan, false) => "\x1b[36m",
            (Tone::Violet, true) => "\x1b[1;35m",
            (Tone::Violet, false) => "\x1b[35m",
            (Tone::Green, true) => "\x1b[1;32m",
            (Tone::Green, false) => "\x1b[32m",
            (Tone::Amber, true) => "\x1b[1;33m",
            (Tone::Amber, false) => "\x1b[33m",
            (Tone::Red, true) => "\x1b[1;31m",
            (Tone::Red, false) => "\x1b[31m",
            (Tone::Muted, _) => "\x1b[90m",
            (Tone::Bright, true) => "\x1b[1;97m",
            (Tone::Bright, false) => "\x1b[37m",
        },
    }
}

fn border_code(level: ColorLevel) -> &'static str {
    match level {
        ColorLevel::None => "",
        ColorLevel::TrueColor => "\x1b[38;2;64;78;112m",
        ColorLevel::Ansi16 => "\x1b[90m",
    }
}

fn reset_code(level: ColorLevel) -> &'static str {
    if level == ColorLevel::None {
        ""
    } else {
        "\x1b[0m"
    }
}

fn render_pill(level: ColorLevel, tone: Tone, text: &str) -> (String, usize) {
    let width = text.chars().count() + 2;
    let rendered = match level {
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
            format!("{}[{text}]\x1b[0m", fg_code(level, tone, true))
        }
    };
    (rendered, width)
}

fn render_frame(
    spec: &MenuSpec,
    selected: usize,
    scroll_top: &mut usize,
    cols: u16,
    rows: u16,
    level: ColorLevel,
) -> String {
    let width = box_width(cols);
    let inner = width.saturating_sub(2);
    let target_rows = usize::from(rows);
    let bc = border_code(level);
    let rst = reset_code(level);

    let mut lines: Vec<String> = Vec::with_capacity(target_rows.max(16));

    // Top border
    lines.push(format!("{bc}╭{}╮{rst}", "─".repeat(inner)));

    // Header title + version row
    let ver_text = format!("v{}", spec.version);
    let ver_len = ver_text.chars().count();
    let max_title = inner.saturating_sub(ver_len + 6);
    let title_plain = truncate_chars(&format!("◈ {}", spec.title), max_title);
    let title_len = title_plain.chars().count();
    let gap = inner.saturating_sub(title_len + ver_len + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{title_plain}{rst}{}{}{ver_text}{rst}  {bc}│{rst}",
        fg_code(level, Tone::Cyan, true),
        " ".repeat(gap),
        fg_code(level, Tone::Violet, true),
    ));

    // Optional subtitle + status chips row
    if spec.subtitle.is_some() || !spec.status_chips.is_empty() {
        let mut content = String::new();
        let mut used = 0usize;
        if let Some(sub) = &spec.subtitle {
            let clipped = truncate_chars(sub, inner.saturating_sub(4));
            used += clipped.chars().count();
            content.push_str(fg_code(level, Tone::Muted, false));
            content.push_str(&clipped);
            content.push_str(rst);
        }
        for (chip_text, tone) in &spec.status_chips {
            let sep = if used > 0 { 1 } else { 0 };
            let pill_w = chip_text.chars().count() + 2;
            if used + sep + pill_w > inner.saturating_sub(4) {
                break;
            }
            if sep > 0 {
                content.push(' ');
                used += 1;
            }
            let (pill_str, w) = render_pill(level, *tone, chip_text);
            content.push_str(&pill_str);
            used += w;
        }
        let pad = inner.saturating_sub(used + 4);
        lines.push(format!(
            "{bc}│{rst}  {content}{}  {bc}│{rst}",
            " ".repeat(pad)
        ));
    }

    // Divider under header
    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));

    // Optional inline toast banner
    if let Some((tone, msg)) = &spec.banner {
        let icon = match tone {
            Tone::Green => "✓",
            Tone::Amber => "!",
            Tone::Red => "✕",
            _ => "›",
        };
        let clipped = truncate_chars(&format!("{icon} {msg}"), inner.saturating_sub(4));
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, *tone, true),
            " ".repeat(pad)
        ));
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    }

    let has_detail_row = spec
        .items
        .get(selected)
        .and_then(|i| i.detail.as_ref())
        .is_some();
    let bottom_chrome_rows = usize::from(has_detail_row) * 2 + 3;

    // Optional summary lines (keep at least 3 rows for items + 1 divider row)
    let available_summary_slots = target_rows
        .saturating_sub(lines.len() + bottom_chrome_rows + 4)
        .min(12);
    if !spec.summary_lines.is_empty() && available_summary_slots > 0 {
        let (shown_summary, show_more) = if spec.summary_lines.len() <= available_summary_slots {
            (spec.summary_lines.len(), false)
        } else if available_summary_slots >= 2 {
            (available_summary_slots - 1, true)
        } else {
            (1, false)
        };
        for line in spec.summary_lines.iter().take(shown_summary) {
            let clipped = truncate_chars(line, inner.saturating_sub(4));
            let pad = inner.saturating_sub(clipped.chars().count() + 4);
            lines.push(format!(
                "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
                fg_code(level, Tone::Muted, false),
                " ".repeat(pad)
            ));
        }
        if show_more {
            let more = format!("… +{} more", spec.summary_lines.len() - shown_summary);
            let clipped = truncate_chars(&more, inner.saturating_sub(4));
            let pad = inner.saturating_sub(clipped.chars().count() + 4);
            lines.push(format!(
                "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
                fg_code(level, Tone::Muted, false),
                " ".repeat(pad)
            ));
        }
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    }

    // Calculate available vertical budget for selectable rows
    let viewport_budget = target_rows.saturating_sub(lines.len() + bottom_chrome_rows);
    let list_budget = if spec.items.len() <= viewport_budget {
        spec.items.len().max(1)
    } else {
        viewport_budget.saturating_sub(2).max(1)
    };

    let (start, end) = compute_viewport(spec.items.len(), selected, scroll_top, list_budget);

    if start > 0 {
        let hint = format!("▲ {start} more above");
        let clipped = truncate_chars(&hint, inner.saturating_sub(4));
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Muted, false),
            " ".repeat(pad)
        ));
    }

    for (idx, item) in spec.items.iter().enumerate().take(end).skip(start) {
        let active = idx == selected;
        let row = render_item_row(item, active, inner, level);
        lines.push(format!("{bc}│{rst}{row}{bc}│{rst}"));
    }

    let hidden_below = spec.items.len().saturating_sub(end);
    if hidden_below > 0 {
        let hint = format!("▼ {hidden_below} more below");
        let clipped = truncate_chars(&hint, inner.saturating_sub(4));
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Muted, false),
            " ".repeat(pad)
        ));
    }

    // Pad vertical space so the HUD fills the full terminal height cleanly
    let target_before_bottom = target_rows.saturating_sub(bottom_chrome_rows);
    if lines.len() < target_before_bottom {
        let blank_row = format!("{bc}│{rst}{}{bc}│{rst}", " ".repeat(inner));
        while lines.len() < target_before_bottom {
            lines.push(blank_row.clone());
        }
    }

    // Selected item detail bar (contextual HUD readout)
    if let Some(detail) = spec.items.get(selected).and_then(|i| i.detail.as_ref()) {
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
        let clipped = truncate_chars(&format!("› {detail}"), inner.saturating_sub(4));
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Cyan, false),
            " ".repeat(pad)
        ));
    }

    // Footer divider & keybind hints
    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    let footer_clipped = truncate_chars(&spec.footer_hint, inner.saturating_sub(4));
    let footer_pad = inner.saturating_sub(footer_clipped.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{footer_clipped}{rst}{}  {bc}│{rst}",
        fg_code(level, Tone::Muted, false),
        " ".repeat(footer_pad)
    ));

    // Bottom border (joined without trailing newline so full-height frames never scroll)
    lines.push(format!("{bc}╰{}╯{rst}", "─".repeat(inner)));
    lines.join("\r\n")
}

fn render_item_row(item: &MenuItem, active: bool, inner: usize, level: ColorLevel) -> String {
    let rst = reset_code(level);
    let hotkey_prefix = item
        .hotkey
        .map(|k| format!("[{}] ", k.to_ascii_uppercase()))
        .unwrap_or_default();
    let badge_plain_w = item
        .badge
        .as_ref()
        .map(|(text, _)| text.chars().count() + 3) // 1 space + [text] or ` text `
        .unwrap_or(0);

    // Leading gutter is 4 chars: "▍ ▸ " (active) or "    " (inactive)
    let lead_w = 4usize;
    let right_pad_w = 2usize;
    let available_without_badge =
        inner.saturating_sub(lead_w + hotkey_prefix.chars().count() + right_pad_w);
    let show_badge = badge_plain_w > 0 && available_without_badge >= badge_plain_w + 4;
    let effective_badge_w = if show_badge { badge_plain_w } else { 0 };
    let max_label_w = available_without_badge.saturating_sub(effective_badge_w);
    let label = truncate_chars(&item.label, max_label_w);
    let content_w =
        lead_w + hotkey_prefix.chars().count() + label.chars().count() + effective_badge_w;
    let gap = inner.saturating_sub(content_w + right_pad_w);

    if active {
        match level {
            ColorLevel::TrueColor => {
                // Full-width glowing dark-cyan highlight bar
                let bg = "\x1b[48;2;14;44;66m";
                let mut line = String::new();
                line.push_str(bg);
                line.push_str("\x1b[1;38;2;0;229;255m▍ ▸ ");
                if !hotkey_prefix.is_empty() {
                    line.push_str("\x1b[1;38;2;138;216;255m");
                    line.push_str(&hotkey_prefix);
                }
                line.push_str("\x1b[1;38;2;244;250;255m");
                line.push_str(&label);
                line.push_str(&" ".repeat(gap));
                if show_badge {
                    if let Some((badge_text, tone)) = &item.badge {
                        line.push(' ');
                        line.push_str(fg_code(level, *tone, true));
                        line.push_str(bg);
                        line.push('[');
                        line.push_str(badge_text);
                        line.push(']');
                    }
                }
                line.push_str(bg);
                line.push_str("  ");
                line.push_str(rst);
                line
            }
            ColorLevel::Ansi16 => {
                let mut line = String::from("\x1b[1;30;46m> ");
                line.push_str("  ");
                line.push_str(&hotkey_prefix);
                line.push_str(&label);
                line.push_str(&" ".repeat(gap));
                if show_badge {
                    if let Some((badge_text, _)) = &item.badge {
                        line.push_str(&format!(" [{badge_text}]"));
                    }
                }
                line.push_str("  \x1b[0m");
                line
            }
            ColorLevel::None => {
                let mut line = format!(">   {hotkey_prefix}{label}{}", " ".repeat(gap));
                if show_badge {
                    if let Some((badge_text, _)) = &item.badge {
                        line.push_str(&format!(" [{badge_text}]"));
                    }
                }
                line.push_str("  ");
                line
            }
        }
    } else {
        let mut line = String::from("    ");
        if !hotkey_prefix.is_empty() {
            line.push_str(fg_code(
                level,
                if item.disabled {
                    Tone::Muted
                } else {
                    Tone::Violet
                },
                false,
            ));
            line.push_str(&hotkey_prefix);
            line.push_str(rst);
        }
        line.push_str(fg_code(
            level,
            if item.disabled {
                Tone::Muted
            } else {
                Tone::Bright
            },
            false,
        ));
        line.push_str(&label);
        line.push_str(rst);
        line.push_str(&" ".repeat(gap));
        if show_badge {
            if let Some((badge_text, tone)) = &item.badge {
                line.push(' ');
                let (pill_str, _) = render_pill(
                    level,
                    if item.disabled { Tone::Muted } else { *tone },
                    badge_text,
                );
                line.push_str(&pill_str);
            }
        }
        line.push_str("  ");
        line
    }
}

#[derive(Clone, Debug)]
pub struct ProgressSpec {
    pub title: String,
    pub subtitle: Option<String>,
    pub version: String,
    pub initial_stage: String,
    pub footer_hint: String,
}

impl ProgressSpec {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            version: version.into(),
            initial_stage: "Working...".into(),
            footer_hint: "Please wait — running inside Hoho Rejoiner".into(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        let value = subtitle.into();
        if !value.is_empty() {
            self.subtitle = Some(value);
        }
        self
    }

    pub fn initial_stage(mut self, stage: impl Into<String>) -> Self {
        self.initial_stage = stage.into();
        self
    }
}

#[derive(Clone, Debug)]
struct ProgressUpdate {
    percent: Option<u8>,
    stage: Option<String>,
    detail: Option<String>,
    log: Option<(Tone, String)>,
}

#[derive(Clone)]
pub struct ProgressReporter {
    tx: Option<Sender<ProgressUpdate>>,
}

impl ProgressReporter {
    pub fn noop() -> Self {
        Self { tx: None }
    }

    pub fn set(&self, percent: u8, stage: impl Into<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(ProgressUpdate {
                percent: Some(percent.min(100)),
                stage: Some(stage.into()),
                detail: None,
                log: None,
            });
        }
    }

    pub fn set_detail(&self, percent: u8, stage: impl Into<String>, detail: impl Into<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(ProgressUpdate {
                percent: Some(percent.min(100)),
                stage: Some(stage.into()),
                detail: Some(detail.into()),
                log: None,
            });
        }
    }

    pub fn log(&self, tone: Tone, message: impl Into<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(ProgressUpdate {
                percent: None,
                stage: None,
                detail: None,
                log: Some((tone, message.into())),
            });
        }
    }
}

pub fn run_with_progress<T, F>(spec: &ProgressSpec, work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(ProgressReporter) -> Result<T> + Send + 'static,
{
    if !is_interactive() {
        return work(ProgressReporter::noop());
    }

    let mut guard = match TerminalGuard::enter() {
        Ok(guard) => guard,
        Err(_) => return work(ProgressReporter::noop()),
    };

    let (tx, rx) = mpsc::channel::<ProgressUpdate>();
    let (done_tx, done_rx) = mpsc::channel::<Result<T>>();
    let reporter = ProgressReporter { tx: Some(tx) };
    let worker = thread::spawn(move || {
        let outcome = work(reporter);
        let _ = done_tx.send(outcome);
    });

    let mut percent: u8 = 0;
    let mut stage = spec.initial_stage.clone();
    let mut detail = String::new();
    let mut logs: Vec<(Tone, String)> = Vec::new();
    let mut tick: usize = 0;
    let (mut cols, mut rows) = terminal::size().unwrap_or((80, 24));
    let started = Instant::now();

    loop {
        while let Ok(update) = rx.try_recv() {
            if let Some(p) = update.percent {
                percent = p;
            }
            if let Some(s) = update.stage {
                stage = s;
            }
            if let Some(d) = update.detail {
                detail = d;
            }
            if let Some(entry) = update.log {
                logs.push(entry);
            }
        }

        if let Ok((live_cols, live_rows)) = terminal::size() {
            if live_cols > 0 && live_rows > 0 {
                cols = live_cols;
                rows = live_rows;
            }
        }

        let frame = render_progress_frame(
            spec,
            percent,
            &stage,
            &detail,
            &logs,
            tick,
            started.elapsed(),
            cols,
            rows,
            ui::color_level(),
        );
        let _ = guard.draw(&frame);

        if let Ok(result) = done_rx.try_recv() {
            // Drain any final progress updates and briefly show 100% if work succeeded.
            while let Ok(update) = rx.try_recv() {
                if let Some(p) = update.percent {
                    percent = p;
                }
                if let Some(s) = update.stage {
                    stage = s;
                }
                if let Some(d) = update.detail {
                    detail = d;
                }
                if let Some(entry) = update.log {
                    logs.push(entry);
                }
            }
            if result.is_ok() && percent < 100 {
                percent = 100;
            }
            let final_frame = render_progress_frame(
                spec,
                percent,
                &stage,
                &detail,
                &logs,
                tick,
                started.elapsed(),
                cols,
                rows,
                ui::color_level(),
            );
            let _ = guard.draw(&final_frame);
            let _ = worker.join();
            return result;
        }

        if event::poll(Duration::from_millis(70)).unwrap_or(false) {
            if let Ok(Event::Resize(new_cols, new_rows)) = event::read() {
                if new_cols > 0 && new_rows > 0 {
                    cols = new_cols;
                    rows = new_rows;
                }
            }
        }
        tick = tick.wrapping_add(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_progress_frame(
    spec: &ProgressSpec,
    percent: u8,
    stage: &str,
    detail: &str,
    logs: &[(Tone, String)],
    tick: usize,
    elapsed: Duration,
    cols: u16,
    rows: u16,
    level: ColorLevel,
) -> String {
    const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

    let width = box_width(cols);
    let inner = width.saturating_sub(2);
    let target_rows = usize::from(rows);
    let bc = border_code(level);
    let rst = reset_code(level);
    let mut lines: Vec<String> = Vec::with_capacity(target_rows.max(16));

    // Top border
    lines.push(format!("{bc}╭{}╮{rst}", "─".repeat(inner)));

    // Header
    let ver_text = format!("v{}", spec.version);
    let ver_len = ver_text.chars().count();
    let max_title = inner.saturating_sub(ver_len + 6);
    let title_plain = truncate_chars(&format!("◈ {}", spec.title), max_title);
    let gap = inner.saturating_sub(title_plain.chars().count() + ver_len + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{title_plain}{rst}{}{}{ver_text}{rst}  {bc}│{rst}",
        fg_code(level, Tone::Cyan, true),
        " ".repeat(gap),
        fg_code(level, Tone::Violet, true),
    ));

    if let Some(sub) = &spec.subtitle {
        let clipped = truncate_chars(sub, inner.saturating_sub(4));
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Muted, false),
            " ".repeat(pad)
        ));
    }

    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));

    // Blank spacer
    let blank_row = format!("{bc}│{rst}{}{bc}│{rst}", " ".repeat(inner));
    lines.push(blank_row.clone());

    // Stage + spinner + elapsed time
    let spin = if percent >= 100 {
        "✓"
    } else {
        SPINNER[tick % SPINNER.len()]
    };
    let elapsed_txt = format!("{:.1}s", elapsed.as_secs_f64());
    let stage_max = inner.saturating_sub(elapsed_txt.chars().count() + 8);
    let stage_clipped = truncate_chars(&format!("{spin} {stage}"), stage_max);
    let stage_gap =
        inner.saturating_sub(stage_clipped.chars().count() + elapsed_txt.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{stage_clipped}{rst}{}{}{elapsed_txt}{rst}  {bc}│{rst}",
        fg_code(
            level,
            if percent >= 100 {
                Tone::Green
            } else {
                Tone::Cyan
            },
            true
        ),
        " ".repeat(stage_gap),
        fg_code(level, Tone::Muted, false),
    ));

    // Full-width visual progress bar
    let pct_label = format!("{:>3}%", percent.min(100));
    let bar_w = inner.saturating_sub(pct_label.chars().count() + 6).max(8);
    let filled = (bar_w * usize::from(percent.min(100))) / 100;
    let empty = bar_w.saturating_sub(filled);
    let bar_used = filled + empty + 2 + pct_label.chars().count();
    let bar_pad = inner.saturating_sub(bar_used + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{}{rst}{}{}{rst}  {}{pct_label}{rst}{}  {bc}│{rst}",
        fg_code(
            level,
            if percent >= 100 {
                Tone::Green
            } else {
                Tone::Cyan
            },
            true
        ),
        "━".repeat(filled),
        fg_code(level, Tone::Muted, false),
        "░".repeat(empty),
        fg_code(level, Tone::Bright, true),
        " ".repeat(bar_pad),
    ));

    if !detail.is_empty() {
        let det_clipped = truncate_chars(detail, inner.saturating_sub(4));
        let det_pad = inner.saturating_sub(det_clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{det_clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Muted, false),
            " ".repeat(det_pad)
        ));
    }

    lines.push(blank_row.clone());

    // Activity feed of completed steps
    let bottom_chrome_rows = 3usize;
    let available_log_rows = target_rows.saturating_sub(lines.len() + bottom_chrome_rows + 1);
    if !logs.is_empty() && available_log_rows > 0 {
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
        let skip = logs.len().saturating_sub(available_log_rows);
        for (tone, msg) in logs.iter().skip(skip) {
            let icon = match tone {
                Tone::Green => "✓",
                Tone::Amber => "!",
                Tone::Red => "✕",
                _ => "›",
            };
            let clipped = truncate_chars(&format!("{icon} {msg}"), inner.saturating_sub(4));
            let pad = inner.saturating_sub(clipped.chars().count() + 4);
            lines.push(format!(
                "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
                fg_code(level, *tone, *tone != Tone::Muted),
                " ".repeat(pad)
            ));
        }
    }

    // Pad vertical space to full terminal height
    let target_before_bottom = target_rows.saturating_sub(bottom_chrome_rows);
    while lines.len() < target_before_bottom {
        lines.push(blank_row.clone());
    }

    // Footer
    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    let footer_clipped = truncate_chars(&spec.footer_hint, inner.saturating_sub(4));
    let footer_pad = inner.saturating_sub(footer_clipped.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{footer_clipped}{rst}{}  {bc}│{rst}",
        fg_code(level, Tone::Muted, false),
        " ".repeat(footer_pad)
    ));
    lines.push(format!("{bc}╰{}╯{rst}", "─".repeat(inner)));
    lines.join("\r\n")
}

#[derive(Clone, Debug)]
pub enum ViewerLine {
    Heading(String),
    Entry {
        tone: Tone,
        icon: String,
        text: String,
    },
    KeyValue {
        label: String,
        value: String,
        tone: Tone,
    },
    Text(String),
    Divider,
    Blank,
}

impl ViewerLine {
    pub fn heading(text: impl Into<String>) -> Self {
        Self::Heading(text.into())
    }

    pub fn entry(tone: Tone, icon: impl Into<String>, text: impl Into<String>) -> Self {
        Self::Entry {
            tone,
            icon: icon.into(),
            text: text.into(),
        }
    }

    pub fn kv(label: impl Into<String>, value: impl Into<String>, tone: Tone) -> Self {
        Self::KeyValue {
            label: label.into(),
            value: value.into(),
            tone,
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }
}

#[derive(Clone, Debug)]
pub struct ViewerSpec {
    pub title: String,
    pub subtitle: Option<String>,
    pub version: String,
    pub status_chips: Vec<(String, Tone)>,
    pub banner: Option<(Tone, String)>,
    pub lines: Vec<ViewerLine>,
    pub allow_retry: bool,
    pub footer_hint: String,
}

impl ViewerSpec {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            version: version.into(),
            status_chips: Vec::new(),
            banner: None,
            lines: Vec::new(),
            allow_retry: false,
            footer_hint: "↑↓ Scroll · PgUp/PgDn · Enter / Esc Back".into(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        let value = subtitle.into();
        if !value.is_empty() {
            self.subtitle = Some(value);
        }
        self
    }

    pub fn chip(mut self, text: impl Into<String>, tone: Tone) -> Self {
        let value = text.into();
        if !value.is_empty() {
            self.status_chips.push((value, tone));
        }
        self
    }

    pub fn banner(mut self, banner: Option<(Tone, String)>) -> Self {
        self.banner = banner;
        self
    }

    pub fn line(mut self, line: ViewerLine) -> Self {
        self.lines.push(line);
        self
    }

    pub fn allow_retry(mut self, allow: bool) -> Self {
        self.allow_retry = allow;
        self
    }

    pub fn footer(mut self, hint: impl Into<String>) -> Self {
        self.footer_hint = hint.into();
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewerOutcome {
    Back,
    Retry,
}

pub fn show_viewer(spec: &ViewerSpec) -> Result<ViewerOutcome> {
    if !is_interactive() {
        println!();
        ui::header(&spec.title, &spec.version);
        if let Some((tone, msg)) = &spec.banner {
            match tone {
                Tone::Green => ui::success(msg),
                Tone::Amber => ui::warning(msg),
                Tone::Red => ui::error(msg),
                _ => ui::info(msg),
            }
        }
        for line in &spec.lines {
            match line {
                ViewerLine::Heading(text) => println!("\n  {text}"),
                ViewerLine::Entry { icon, text, .. } => println!("  {icon} {text}"),
                ViewerLine::KeyValue { label, value, .. } => println!("  {label}: {value}"),
                ViewerLine::Text(text) => println!("  {text}"),
                ViewerLine::Divider => println!("  ----------------------------------------"),
                ViewerLine::Blank => println!(),
            }
        }
        return Ok(ViewerOutcome::Back);
    }

    let mut guard = match TerminalGuard::enter() {
        Ok(guard) => guard,
        Err(_) => return Ok(ViewerOutcome::Back),
    };

    let mut scroll_top: usize = 0;
    let (mut cols, mut rows) = terminal::size().unwrap_or((80, 24));

    loop {
        if let Ok((live_cols, live_rows)) = terminal::size() {
            if live_cols > 0 && live_rows > 0 {
                cols = live_cols;
                rows = live_rows;
            }
        }

        let frame = render_viewer_frame(spec, &mut scroll_top, cols, rows, ui::color_level());
        guard.draw(&frame)?;

        match event::read()? {
            Event::Resize(new_cols, new_rows) => {
                if new_cols > 0 && new_rows > 0 {
                    cols = new_cols;
                    rows = new_rows;
                }
                continue;
            }
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
                {
                    return Ok(ViewerOutcome::Back);
                }
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('K') => {
                        scroll_top = scroll_top.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('J') => {
                        scroll_top = scroll_top.saturating_add(1);
                    }
                    KeyCode::PageUp => {
                        scroll_top = scroll_top.saturating_sub(8);
                    }
                    KeyCode::PageDown => {
                        scroll_top = scroll_top.saturating_add(8);
                    }
                    KeyCode::Home => {
                        scroll_top = 0;
                    }
                    KeyCode::End => {
                        scroll_top = usize::MAX;
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') if spec.allow_retry => {
                        return Ok(ViewerOutcome::Retry);
                    }
                    KeyCode::Enter
                    | KeyCode::Esc
                    | KeyCode::Left
                    | KeyCode::Backspace
                    | KeyCode::Char('q')
                    | KeyCode::Char('Q')
                    | KeyCode::Char('b')
                    | KeyCode::Char('B') => {
                        return Ok(ViewerOutcome::Back);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    let limit = max_width.max(1);
    let mut wrapped = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            wrapped.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut current_len = 0usize;
        for word in raw_line.split_whitespace() {
            let word_len = word.chars().count();
            if current_len == 0 {
                if word_len <= limit {
                    current.push_str(word);
                    current_len = word_len;
                } else {
                    for chunk in split_chars(word, limit) {
                        let len = chunk.chars().count();
                        if len == limit {
                            wrapped.push(chunk);
                        } else {
                            current = chunk;
                            current_len = len;
                        }
                    }
                }
            } else if current_len + 1 + word_len <= limit {
                current.push(' ');
                current.push_str(word);
                current_len += 1 + word_len;
            } else {
                wrapped.push(std::mem::take(&mut current));
                current_len = 0;
                if word_len <= limit {
                    current.push_str(word);
                    current_len = word_len;
                } else {
                    for chunk in split_chars(word, limit) {
                        let len = chunk.chars().count();
                        if len == limit {
                            wrapped.push(chunk);
                        } else {
                            current = chunk;
                            current_len = len;
                        }
                    }
                }
            }
        }
        if !current.is_empty() || wrapped.is_empty() {
            wrapped.push(current);
        }
    }
    wrapped
}

fn split_chars(word: &str, limit: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut count = 0usize;
    for ch in word.chars() {
        buf.push(ch);
        count += 1;
        if count == limit {
            parts.push(std::mem::take(&mut buf));
            count = 0;
        }
    }
    if !buf.is_empty() {
        parts.push(buf);
    }
    parts
}

fn render_viewer_frame(
    spec: &ViewerSpec,
    scroll_top: &mut usize,
    cols: u16,
    rows: u16,
    level: ColorLevel,
) -> String {
    let width = box_width(cols);
    let inner = width.saturating_sub(2);
    let target_rows = usize::from(rows);
    let bc = border_code(level);
    let rst = reset_code(level);
    let content_w = inner.saturating_sub(4).max(1);

    let mut lines: Vec<String> = Vec::with_capacity(target_rows.max(16));

    // Top border
    lines.push(format!("{bc}╭{}╮{rst}", "─".repeat(inner)));

    // Header
    let ver_text = format!("v{}", spec.version);
    let ver_len = ver_text.chars().count();
    let max_title = inner.saturating_sub(ver_len + 6);
    let title_plain = truncate_chars(&format!("◈ {}", spec.title), max_title);
    let gap = inner.saturating_sub(title_plain.chars().count() + ver_len + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{title_plain}{rst}{}{}{ver_text}{rst}  {bc}│{rst}",
        fg_code(level, Tone::Cyan, true),
        " ".repeat(gap),
        fg_code(level, Tone::Violet, true),
    ));

    // Optional subtitle + status chips
    if spec.subtitle.is_some() || !spec.status_chips.is_empty() {
        let mut content = String::new();
        let mut used = 0usize;
        if let Some(sub) = &spec.subtitle {
            let clipped = truncate_chars(sub, content_w);
            used += clipped.chars().count();
            content.push_str(fg_code(level, Tone::Muted, false));
            content.push_str(&clipped);
            content.push_str(rst);
        }
        for (chip_text, tone) in &spec.status_chips {
            let sep = if used > 0 { 1 } else { 0 };
            let pill_w = chip_text.chars().count() + 2;
            if used + sep + pill_w > content_w {
                break;
            }
            if sep > 0 {
                content.push(' ');
                used += 1;
            }
            let (pill_str, w) = render_pill(level, *tone, chip_text);
            content.push_str(&pill_str);
            used += w;
        }
        let pad = inner.saturating_sub(used + 4);
        lines.push(format!(
            "{bc}│{rst}  {content}{}  {bc}│{rst}",
            " ".repeat(pad)
        ));
    }

    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));

    if let Some((tone, msg)) = &spec.banner {
        let icon = match tone {
            Tone::Green => "✓",
            Tone::Amber => "!",
            Tone::Red => "✕",
            _ => "›",
        };
        let clipped = truncate_chars(&format!("{icon} {msg}"), content_w);
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, *tone, true),
            " ".repeat(pad)
        ));
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    }

    // Flatten & wrap viewer content into exact-width rows
    let blank_row = format!("{bc}│{rst}{}{bc}│{rst}", " ".repeat(inner));
    let mut rendered_body: Vec<String> = Vec::new();
    for item in &spec.lines {
        match item {
            ViewerLine::Blank => rendered_body.push(blank_row.clone()),
            ViewerLine::Divider => {
                rendered_body.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
            }
            ViewerLine::Heading(text) => {
                for chunk in wrap_text(text, content_w) {
                    let pad = inner.saturating_sub(chunk.chars().count() + 4);
                    rendered_body.push(format!(
                        "{bc}│{rst}  {}{chunk}{rst}{}  {bc}│{rst}",
                        fg_code(level, Tone::Cyan, true),
                        " ".repeat(pad)
                    ));
                }
            }
            ViewerLine::Entry { tone, icon, text } => {
                let prefix_w = icon.chars().count() + 1;
                let wrap_w = content_w.saturating_sub(prefix_w).max(4);
                let chunks = wrap_text(text, wrap_w);
                let indent = " ".repeat(prefix_w);
                for (idx, chunk) in chunks.iter().enumerate() {
                    if idx == 0 {
                        let used = prefix_w + chunk.chars().count();
                        let pad = inner.saturating_sub(used + 4);
                        rendered_body.push(format!(
                            "{bc}│{rst}  {}{icon}{rst} {}{chunk}{rst}{}  {bc}│{rst}",
                            fg_code(level, *tone, true),
                            fg_code(
                                level,
                                if *tone == Tone::Muted {
                                    Tone::Muted
                                } else {
                                    Tone::Bright
                                },
                                false
                            ),
                            " ".repeat(pad)
                        ));
                    } else {
                        let used = prefix_w + chunk.chars().count();
                        let pad = inner.saturating_sub(used + 4);
                        rendered_body.push(format!(
                            "{bc}│{rst}  {indent}{}{chunk}{rst}{}  {bc}│{rst}",
                            fg_code(level, Tone::Muted, false),
                            " ".repeat(pad)
                        ));
                    }
                }
            }
            ViewerLine::KeyValue { label, value, tone } => {
                let label_w = (label.chars().count() + 2).min(content_w.saturating_sub(4).max(1));
                let val_w = content_w.saturating_sub(label_w).max(4);
                let label_clipped = truncate_chars(label, label_w.saturating_sub(2).max(1));
                let chunks = wrap_text(value, val_w);
                let indent = " ".repeat(label_clipped.chars().count() + 2);
                for (idx, chunk) in chunks.iter().enumerate() {
                    if idx == 0 {
                        let used = label_clipped.chars().count() + 2 + chunk.chars().count();
                        let pad = inner.saturating_sub(used + 4);
                        rendered_body.push(format!(
                            "{bc}│{rst}  {}{label_clipped}:{rst} {}{chunk}{rst}{}  {bc}│{rst}",
                            fg_code(level, Tone::Muted, true),
                            fg_code(level, *tone, true),
                            " ".repeat(pad)
                        ));
                    } else {
                        let used = indent.chars().count() + chunk.chars().count();
                        let pad = inner.saturating_sub(used + 4);
                        rendered_body.push(format!(
                            "{bc}│{rst}  {indent}{}{chunk}{rst}{}  {bc}│{rst}",
                            fg_code(level, *tone, false),
                            " ".repeat(pad)
                        ));
                    }
                }
            }
            ViewerLine::Text(text) => {
                for chunk in wrap_text(text, content_w) {
                    let pad = inner.saturating_sub(chunk.chars().count() + 4);
                    rendered_body.push(format!(
                        "{bc}│{rst}  {}{chunk}{rst}{}  {bc}│{rst}",
                        fg_code(level, Tone::Bright, false),
                        " ".repeat(pad)
                    ));
                }
            }
        }
    }

    let bottom_chrome_rows = 3usize;
    let body_budget = target_rows.saturating_sub(lines.len() + bottom_chrome_rows);
    let max_scroll = rendered_body.len().saturating_sub(body_budget.max(1));
    if *scroll_top > max_scroll {
        *scroll_top = max_scroll;
    }

    let end = (*scroll_top + body_budget).min(rendered_body.len());
    for row in rendered_body.iter().take(end).skip(*scroll_top) {
        lines.push(row.clone());
    }

    let target_before_bottom = target_rows.saturating_sub(bottom_chrome_rows);
    while lines.len() < target_before_bottom {
        lines.push(blank_row.clone());
    }

    // Footer with scroll indicator if content exceeds viewport
    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    let scroll_tag = if rendered_body.len() > body_budget && body_budget > 0 {
        format!(
            "  [{}-{}/{}]",
            *scroll_top + 1,
            end.max(*scroll_top + 1),
            rendered_body.len()
        )
    } else {
        String::new()
    };
    let footer_max = content_w.saturating_sub(scroll_tag.chars().count());
    let footer_clipped = truncate_chars(&spec.footer_hint, footer_max);
    let footer_gap =
        inner.saturating_sub(footer_clipped.chars().count() + scroll_tag.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{footer_clipped}{rst}{}{}{scroll_tag}{rst}  {bc}│{rst}",
        fg_code(level, Tone::Muted, false),
        " ".repeat(footer_gap),
        fg_code(level, Tone::Violet, false),
    ));

    lines.push(format!("{bc}╰{}╯{rst}", "─".repeat(inner)));
    lines.join("\r\n")
}

#[derive(Clone, Debug)]
pub struct InputSpec {
    pub title: String,
    pub subtitle: Option<String>,
    pub version: String,
    pub prompt_label: String,
    pub initial_value: String,
    pub placeholder: Option<String>,
    pub hint: Option<String>,
    pub banner: Option<(Tone, String)>,
    pub masked: bool,
    pub footer_hint: String,
}

impl InputSpec {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            version: version.into(),
            prompt_label: "Value".into(),
            initial_value: String::new(),
            placeholder: None,
            hint: None,
            banner: None,
            masked: false,
            footer_hint: "Type to edit · Enter Confirm · Ctrl+U Clear · Esc Cancel".into(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        let value = subtitle.into();
        if !value.is_empty() {
            self.subtitle = Some(value);
        }
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.prompt_label = label.into();
        self
    }

    pub fn initial(mut self, value: impl Into<String>) -> Self {
        self.initial_value = value.into();
        self
    }

    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        let value = text.into();
        if !value.is_empty() {
            self.placeholder = Some(value);
        }
        self
    }

    pub fn hint(mut self, text: impl Into<String>) -> Self {
        let value = text.into();
        if !value.is_empty() {
            self.hint = Some(value);
        }
        self
    }

    pub fn banner(mut self, banner: Option<(Tone, String)>) -> Self {
        self.banner = banner;
        self
    }

    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }
}

pub fn confirm(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    summary: impl Into<String>,
    confirm_label: impl Into<String>,
    cancel_label: impl Into<String>,
    danger: bool,
) -> Result<bool> {
    let badge_text = if danger { "CONFIRM" } else { "YES" };
    let badge_tone = if danger { Tone::Red } else { Tone::Green };
    let mut spec = MenuSpec::new(title, env!("CARGO_PKG_VERSION"))
        .subtitle(subtitle)
        .item(
            MenuItem::new(confirm_label)
                .hotkey('y')
                .badge(badge_text, badge_tone)
                .detail("Press Enter or Y to confirm this action"),
        )
        .item(
            MenuItem::new(cancel_label)
                .hotkey('n')
                .badge("CANCEL", Tone::Muted)
                .detail("Press Enter, N, or Esc to go back without changes"),
        )
        .initial_selection(usize::from(danger))
        .footer("↑↓ Select · Y Confirm · N / Esc Cancel");

    let summary_text = summary.into();
    if !summary_text.is_empty() {
        spec = spec.summary(summary_text);
    }

    Ok(matches!(select(&spec)?, Some(0)))
}

pub fn prompt_input(spec: &InputSpec) -> Result<Option<String>> {
    if !is_interactive() {
        let mut stdout = io::stdout();
        if spec.masked {
            let value = rpassword::prompt_password(format!("{}: ", spec.prompt_label))?;
            return Ok(Some(value.trim().to_owned()));
        }
        if spec.initial_value.is_empty() {
            print!("{}: ", spec.prompt_label);
        } else {
            print!("{} [{}]: ", spec.prompt_label, spec.initial_value);
        }
        stdout.flush()?;
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        return Ok(Some(if trimmed.is_empty() {
            spec.initial_value.clone()
        } else {
            trimmed.to_owned()
        }));
    }

    let mut guard = match TerminalGuard::enter() {
        Ok(guard) => guard,
        Err(_) => return Ok(None),
    };

    let mut chars: Vec<char> = spec.initial_value.chars().collect();
    let mut cursor = chars.len();
    let (mut cols, mut rows) = terminal::size().unwrap_or((80, 24));

    loop {
        if let Ok((live_cols, live_rows)) = terminal::size() {
            if live_cols > 0 && live_rows > 0 {
                cols = live_cols;
                rows = live_rows;
            }
        }

        let frame = render_input_frame(spec, &chars, cursor, cols, rows, ui::color_level());
        guard.draw(&frame)?;

        match event::read()? {
            Event::Resize(new_cols, new_rows) => {
                if new_cols > 0 && new_rows > 0 {
                    cols = new_cols;
                    rows = new_rows;
                }
                continue;
            }
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                if key.modifiers.contains(KeyModifiers::CONTROL) {
                    match key.code {
                        KeyCode::Char('c') | KeyCode::Char('C') => return Ok(None),
                        KeyCode::Char('u') | KeyCode::Char('U') => {
                            chars.clear();
                            cursor = 0;
                        }
                        _ => {}
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Enter => {
                        let out: String = chars.into_iter().collect();
                        return Ok(Some(out.trim().to_owned()));
                    }
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Backspace => {
                        if cursor > 0 {
                            cursor -= 1;
                            chars.remove(cursor);
                        }
                    }
                    KeyCode::Delete => {
                        if cursor < chars.len() {
                            chars.remove(cursor);
                        }
                    }
                    KeyCode::Left => {
                        cursor = cursor.saturating_sub(1);
                    }
                    KeyCode::Right => {
                        if cursor < chars.len() {
                            cursor += 1;
                        }
                    }
                    KeyCode::Home => {
                        cursor = 0;
                    }
                    KeyCode::End => {
                        cursor = chars.len();
                    }
                    KeyCode::Char(ch)
                        if !key.modifiers.contains(KeyModifiers::ALT) && !ch.is_control() =>
                    {
                        chars.insert(cursor, ch);
                        cursor += 1;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn render_input_frame(
    spec: &InputSpec,
    chars: &[char],
    cursor: usize,
    cols: u16,
    rows: u16,
    level: ColorLevel,
) -> String {
    let width = box_width(cols);
    let inner = width.saturating_sub(2);
    let target_rows = usize::from(rows);
    let bc = border_code(level);
    let rst = reset_code(level);
    let content_w = inner.saturating_sub(4).max(1);
    let blank_row = format!("{bc}│{rst}{}{bc}│{rst}", " ".repeat(inner));

    let mut lines: Vec<String> = Vec::with_capacity(target_rows.max(16));

    // Top border
    lines.push(format!("{bc}╭{}╮{rst}", "─".repeat(inner)));

    // Header
    let ver_text = format!("v{}", spec.version);
    let ver_len = ver_text.chars().count();
    let max_title = inner.saturating_sub(ver_len + 6);
    let title_plain = truncate_chars(&format!("◈ {}", spec.title), max_title);
    let gap = inner.saturating_sub(title_plain.chars().count() + ver_len + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{title_plain}{rst}{}{}{ver_text}{rst}  {bc}│{rst}",
        fg_code(level, Tone::Cyan, true),
        " ".repeat(gap),
        fg_code(level, Tone::Violet, true),
    ));

    if let Some(sub) = &spec.subtitle {
        let clipped = truncate_chars(sub, content_w);
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, Tone::Muted, false),
            " ".repeat(pad)
        ));
    }

    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));

    if let Some((tone, msg)) = &spec.banner {
        let icon = match tone {
            Tone::Green => "✓",
            Tone::Amber => "!",
            Tone::Red => "✕",
            _ => "›",
        };
        let clipped = truncate_chars(&format!("{icon} {msg}"), content_w);
        let pad = inner.saturating_sub(clipped.chars().count() + 4);
        lines.push(format!(
            "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
            fg_code(level, *tone, true),
            " ".repeat(pad)
        ));
        lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    }

    lines.push(blank_row.clone());

    // Prompt label
    let label_clipped = truncate_chars(&spec.prompt_label, content_w);
    let label_pad = inner.saturating_sub(label_clipped.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{label_clipped}{rst}{}  {bc}│{rst}",
        fg_code(level, Tone::Cyan, true),
        " ".repeat(label_pad)
    ));

    // Framed input box inside the HUD
    let field_inner_w = content_w.saturating_sub(4).max(4);
    let box_bar = "─".repeat(field_inner_w + 2);
    let box_pad = inner.saturating_sub(field_inner_w + 4 + 4);
    lines.push(format!(
        "{bc}│{rst}  {bc}┌{box_bar}┐{rst}{}  {bc}│{rst}",
        " ".repeat(box_pad)
    ));

    // Compute visible text window around cursor (reserve 1 char for cursor glyph)
    let display_chars: Vec<char> = if spec.masked {
        vec!['•'; chars.len()]
    } else {
        chars.to_vec()
    };
    let cursor_clamped = cursor.min(display_chars.len());
    let (field_rendered, field_used) = if display_chars.is_empty() {
        let placeholder = spec.placeholder.as_deref().unwrap_or("");
        let ph_max = field_inner_w.saturating_sub(1);
        let ph_clipped = truncate_chars(placeholder, ph_max);
        let used = 1 + ph_clipped.chars().count();
        let rendered = format!(
            "{}█{rst}{}{ph_clipped}{rst}",
            fg_code(level, Tone::Cyan, true),
            fg_code(level, Tone::Muted, false),
        );
        (rendered, used)
    } else {
        let max_visible = field_inner_w.saturating_sub(1).max(1);
        let win_start = cursor_clamped.saturating_sub(max_visible);
        let win_end = (win_start + max_visible).min(display_chars.len());
        let before: String = display_chars[win_start..cursor_clamped].iter().collect();
        let after: String = display_chars[cursor_clamped..win_end].iter().collect();
        let used = before.chars().count() + 1 + after.chars().count();
        let rendered = format!(
            "{}{before}{rst}{}█{rst}{}{after}{rst}",
            fg_code(level, Tone::Bright, true),
            fg_code(level, Tone::Cyan, true),
            fg_code(level, Tone::Bright, true),
        );
        (rendered, used)
    };
    let field_pad = field_inner_w.saturating_sub(field_used);
    lines.push(format!(
        "{bc}│{rst}  {bc}│{rst} {field_rendered}{} {bc}│{rst}{}  {bc}│{rst}",
        " ".repeat(field_pad),
        " ".repeat(box_pad)
    ));
    lines.push(format!(
        "{bc}│{rst}  {bc}└{box_bar}┘{rst}{}  {bc}│{rst}",
        " ".repeat(box_pad)
    ));

    let bottom_chrome_rows = 3usize;
    let target_before_bottom = target_rows.saturating_sub(bottom_chrome_rows);

    if let Some(hint) = &spec.hint {
        let remaining = target_before_bottom.saturating_sub(lines.len());
        if remaining >= 2 {
            lines.push(blank_row.clone());
            let max_hint_lines = remaining - 1;
            for chunk in wrap_text(hint, content_w).into_iter().take(max_hint_lines) {
                let pad = inner.saturating_sub(chunk.chars().count() + 4);
                lines.push(format!(
                    "{bc}│{rst}  {}{chunk}{rst}{}  {bc}│{rst}",
                    fg_code(level, Tone::Muted, false),
                    " ".repeat(pad)
                ));
            }
        } else if remaining == 1 {
            let clipped = truncate_chars(hint, content_w);
            let pad = inner.saturating_sub(clipped.chars().count() + 4);
            lines.push(format!(
                "{bc}│{rst}  {}{clipped}{rst}{}  {bc}│{rst}",
                fg_code(level, Tone::Muted, false),
                " ".repeat(pad)
            ));
        }
    }

    // Pad vertical space to full terminal height
    while lines.len() < target_before_bottom {
        lines.push(blank_row.clone());
    }

    // Footer
    lines.push(format!("{bc}├{}┤{rst}", "─".repeat(inner)));
    let footer_clipped = truncate_chars(&spec.footer_hint, content_w);
    let footer_pad = inner.saturating_sub(footer_clipped.chars().count() + 4);
    lines.push(format!(
        "{bc}│{rst}  {}{footer_clipped}{rst}{}  {bc}│{rst}",
        fg_code(level, Tone::Muted, false),
        " ".repeat(footer_pad)
    ));
    lines.push(format!("{bc}╰{}╯{rst}", "─".repeat(inner)));
    lines.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_wraps_and_skips_disabled_items() {
        let items = vec![
            MenuItem::new("One").hotkey('1'),
            MenuItem::new("Two").hotkey('2').disabled(true),
            MenuItem::new("Three").hotkey('3'),
        ];
        assert_eq!(next_selectable(&items, 0), 2);
        assert_eq!(next_selectable(&items, 2), 0);
        assert_eq!(prev_selectable(&items, 0), 2);
        assert_eq!(prev_selectable(&items, 2), 0);
        assert_eq!(find_hotkey(&items, '2'), None);
        assert_eq!(find_hotkey(&items, '3'), Some(2));
    }

    #[test]
    fn viewport_scrolls_smoothly_around_selection() {
        let mut scroll_top = 0;
        assert_eq!(compute_viewport(10, 0, &mut scroll_top, 4), (0, 4));
        assert_eq!(compute_viewport(10, 5, &mut scroll_top, 4), (2, 6));
        assert_eq!(compute_viewport(10, 9, &mut scroll_top, 4), (6, 10));
        assert_eq!(compute_viewport(10, 1, &mut scroll_top, 4), (1, 5));
    }

    #[test]
    fn frame_renders_cleanly_on_narrow_termux_and_wide_desktop() {
        let spec = MenuSpec::new("HOHO REJOINER", "0.1.5")
            .subtitle("Android · Termux")
            .chip("2 ON", Tone::Green)
            .chip("FAST", Tone::Cyan)
            .banner(Some((Tone::Green, "Ready".into())))
            .item(
                MenuItem::new("Start Monitoring")
                    .hotkey('1')
                    .badge("LIVE", Tone::Green)
                    .detail("Launch Roblox and watch for crashes or disconnects"),
            )
            .item(MenuItem::new("Exit").hotkey('q'));

        for (cols, rows) in [(36, 16), (48, 20), (120, 32), (168, 44)] {
            let mut scroll = 0;
            let frame = render_frame(&spec, 0, &mut scroll, cols, rows, ColorLevel::None);
            assert!(frame.contains("HOHO REJOINER"));
            assert!(frame.contains("Start Monitor"));
            if cols >= 48 {
                assert!(frame.contains("Start Monitoring"));
            }
            assert!(frame.contains("[LIVE]"));
            assert!(frame.contains("v0.1.5"));
            assert!(
                !frame.ends_with('\n') && !frame.ends_with('\r'),
                "frame must not end with trailing newline at {cols}x{rows}"
            );

            // Frame must fill the full terminal width and height with zero border drift.
            let lines: Vec<&str> = frame.split("\r\n").collect();
            assert_eq!(
                lines.len(),
                usize::from(rows),
                "frame height mismatch at {cols}x{rows}:\n{frame}"
            );
            for (idx, line) in lines.iter().enumerate() {
                assert_eq!(
                    line.chars().count(),
                    usize::from(cols),
                    "border misalignment on line {idx} at {cols}x{rows}:\n{frame}"
                );
            }
        }
    }

    #[test]
    fn frame_fills_exact_height_when_scrolling_many_items() {
        let mut spec = MenuSpec::new("ACCOUNTS", "0.1.5").subtitle("Scroll check");
        for idx in 1..=20 {
            spec = spec.item(
                MenuItem::new(format!("Account {idx}"))
                    .badge("ON", Tone::Green)
                    .detail(format!("Profile {idx}")),
            );
        }

        let mut scroll = 0;
        for (cols, rows, selected) in [(60, 18, 0), (100, 18, 10), (140, 22, 19)] {
            let frame = render_frame(&spec, selected, &mut scroll, cols, rows, ColorLevel::None);
            assert!(!frame.ends_with('\n') && !frame.ends_with('\r'));
            let lines: Vec<&str> = frame.split("\r\n").collect();
            assert_eq!(lines.len(), usize::from(rows));
            for line in lines {
                assert_eq!(line.chars().count(), usize::from(cols));
            }
        }
    }

    #[test]
    fn progress_and_viewer_frames_fill_terminal_without_overflow() {
        let progress_spec = ProgressSpec::new("CHECKING FOR UPDATES", "0.1.5")
            .subtitle("GitHub Stable Channel")
            .initial_stage("Connecting...");
        let logs = vec![
            (Tone::Green, "Connected to GitHub".to_owned()),
            (Tone::Cyan, "Reading stable.json".to_owned()),
        ];

        for (cols, rows) in [(36, 16), (80, 24), (148, 36)] {
            let frame = render_progress_frame(
                &progress_spec,
                64,
                "Downloading release binary...",
                "4.2 MB / 8.8 MB",
                &logs,
                3,
                Duration::from_millis(1250),
                cols,
                rows,
                ColorLevel::None,
            );
            assert!(!frame.ends_with('\n') && !frame.ends_with('\r'));
            let lines: Vec<&str> = frame.split("\r\n").collect();
            assert_eq!(lines.len(), usize::from(rows));
            for line in lines {
                assert_eq!(line.chars().count(), usize::from(cols));
            }
        }

        let viewer_spec = ViewerSpec::new("DIAGNOSTICS", "0.1.5")
            .subtitle("Windows Host")
            .chip("6 PASS", Tone::Green)
            .chip("1 WARN", Tone::Amber)
            .banner(Some((Tone::Green, "All core systems ready".into())))
            .line(ViewerLine::heading("CHECKS"))
            .line(ViewerLine::entry(
                Tone::Green,
                "✓",
                "Windows OCR · Windows.Media.Ocr engine is available and ready for disconnect checks",
            ))
            .line(ViewerLine::kv("Temp Report", "C:\\Temp\\hoho-rejoiner\\reports\\device-report-latest.json", Tone::Cyan))
            .line(ViewerLine::Divider)
            .line(ViewerLine::text("Press R to re-run or Esc to return."));

        for (cols, rows) in [(36, 16), (80, 24), (160, 40)] {
            let mut scroll = 0;
            let frame =
                render_viewer_frame(&viewer_spec, &mut scroll, cols, rows, ColorLevel::None);
            assert!(!frame.ends_with('\n') && !frame.ends_with('\r'));
            let lines: Vec<&str> = frame.split("\r\n").collect();
            assert_eq!(lines.len(), usize::from(rows));
            for line in lines {
                assert_eq!(line.chars().count(), usize::from(cols));
            }
        }

        let input_spec = InputSpec::new("SEARCH ROBLOX GAMES", "0.1.5")
            .subtitle("Live Roblox search")
            .label("Game name")
            .placeholder("e.g. Blox Fruits")
            .hint("Press Enter to search or Esc to cancel")
            .banner(Some((Tone::Amber, "No results for previous query".into())));
        let long_chars: Vec<char> =
            "Blox Fruits Private Experience With A Very Long Title To Test Horizontal Scrolling"
                .chars()
                .collect();
        for (cols, rows) in [(36, 16), (80, 24), (150, 36)] {
            for (chars, cursor) in [(&[][..], 0usize), (&long_chars[..], long_chars.len())] {
                let frame =
                    render_input_frame(&input_spec, chars, cursor, cols, rows, ColorLevel::None);
                assert!(!frame.ends_with('\n') && !frame.ends_with('\r'));
                let lines: Vec<&str> = frame.split("\r\n").collect();
                assert_eq!(lines.len(), usize::from(rows));
                for line in lines {
                    assert_eq!(line.chars().count(), usize::from(cols));
                }
            }
        }
    }
}
