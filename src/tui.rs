//! Offline terminal dashboard. It never loads a profile or starts the runtime.

use std::io::{self, IsTerminal, Write};

use anyhow::{Context, Result, bail};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode, is_raw_mode_enabled,
    },
};

use crate::DoctorReport;

pub(super) fn run(report: DoctorReport, no_color: bool) -> Result<()> {
    let stdout = io::stdout();
    if !io::stdin().is_terminal()
        || !stdout.is_terminal()
        || std::env::var_os("TERM").is_some_and(|term| term == "dumb")
    {
        bail!("dotrm tui requires an interactive terminal; use dotrm doctor instead");
    }

    let colored = !no_color && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let mut screen =
        Screen::enter(stdout.lock(), colored).context("could not enter the terminal dashboard")?;
    let accent = colored.then(frame_color);
    let mouse = screen.mouse_touched;
    let display =
        event_loop(&mut screen.output, report, accent, mouse).context("dashboard I/O failed");
    let restore = screen
        .restore()
        .context("could not fully restore the terminal");
    match (display, restore) {
        (Err(display), Err(restore)) => Err(display.context(format!("{restore:#}"))),
        (Err(error), _) | (_, Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn frame_color() -> Color {
    // A legacy Win32 console maps extended palette colors to black.
    #[cfg(windows)]
    if !crossterm::ansi_support::supports_ansi() {
        return Color::Yellow;
    }
    Color::AnsiValue(208)
}

struct Screen<W: Write> {
    output: W,
    owns_raw: bool,
    screen_touched: bool,
    mouse_touched: bool,
    colored: bool,
    #[cfg(windows)]
    windows_modes: WindowsModes,
}

impl<W: Write> Screen<W> {
    fn enter(output: W, colored: bool) -> io::Result<Self> {
        let mut screen = Self {
            output,
            owns_raw: false,
            screen_touched: false,
            mouse_touched: false,
            colored,
            #[cfg(windows)]
            windows_modes: WindowsModes::capture(),
        };
        if !is_raw_mode_enabled()? {
            enable_raw_mode()?;
            screen.owns_raw = true;
        }
        // A failed write may already have sent some of these commands.
        screen.screen_touched = true;
        execute!(&mut screen.output, EnterAlternateScreen, Hide)?;
        // Mark before writing: a terminal can receive part of a capture sequence.
        screen.mouse_touched = true;
        if execute!(&mut screen.output, EnableMouseCapture).is_err() {
            // A keyboard-only terminal can still use the dashboard when
            // partial mouse setup can be safely undone.
            execute!(&mut screen.output, DisableMouseCapture)?;
            screen.mouse_touched = false;
        }
        Ok(screen)
    }

    fn restore(&mut self) -> io::Result<()> {
        let mouse = if std::mem::take(&mut self.mouse_touched) {
            execute!(&mut self.output, DisableMouseCapture)
        } else {
            Ok(())
        };
        let display = if std::mem::take(&mut self.screen_touched) {
            let reset = if self.colored {
                execute!(&mut self.output, ResetColor)
            } else {
                Ok(())
            };
            let leave = execute!(&mut self.output, LeaveAlternateScreen);
            let show = execute!(&mut self.output, Show);
            reset.and(leave).and(show)
        } else {
            Ok(())
        };

        // Restore the TTY even when writing a screen or cursor escape failed.
        let raw = if std::mem::take(&mut self.owns_raw) {
            disable_raw_mode()
        } else {
            Ok(())
        };
        #[cfg(windows)]
        let raw = raw.and(self.windows_modes.restore());
        mouse.and(display).and(raw)
    }
}

impl<W: Write> Drop for Screen<W> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

// Crossterm may enable Windows VT output, and its raw-mode cleanup reenables
// standard input flags rather than restoring the caller's exact input mode.
#[cfg(windows)]
struct WindowsModes([Option<(windows_sys::Win32::Foundation::HANDLE, u32)>; 2]);

#[cfg(windows)]
impl WindowsModes {
    fn capture() -> Self {
        use windows_sys::Win32::{
            Foundation::INVALID_HANDLE_VALUE,
            System::Console::{GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        };

        Self([STD_INPUT_HANDLE, STD_OUTPUT_HANDLE].map(|id| {
            // SAFETY: GetStdHandle queries the process console.
            let handle = unsafe { GetStdHandle(id) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut mode = 0;
            // SAFETY: handle is the live standard handle and mode is writable.
            (unsafe { GetConsoleMode(handle, &mut mode) } != 0).then_some((handle, mode))
        }))
    }

    fn restore(&mut self) -> io::Result<()> {
        use windows_sys::Win32::System::Console::SetConsoleMode;

        let mut result = Ok(());
        for state in &mut self.0 {
            if let Some((handle, mode)) = state.take() {
                // SAFETY: handle is from GetStdHandle, untouched by the dashboard.
                if unsafe { SetConsoleMode(handle, mode) } == 0 && result.is_ok() {
                    result = Err(io::Error::last_os_error());
                }
            }
        }
        result
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Page {
    #[default]
    Overview,
    Doctor,
    Help,
    Logs,
    Settings,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::Overview,
        Self::Doctor,
        Self::Help,
        Self::Logs,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Doctor => "Doctor",
            Self::Help => "Help",
            Self::Logs => "Logs",
            Self::Settings => "Settings",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Overview => Self::Doctor,
            Self::Doctor => Self::Help,
            Self::Help => Self::Logs,
            Self::Logs => Self::Settings,
            Self::Settings => Self::Overview,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::Overview => Self::Settings,
            Self::Settings => Self::Logs,
            Self::Logs => Self::Help,
            Self::Doctor => Self::Overview,
            Self::Help => Self::Doctor,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Ignore,
    Redraw,
    Exit,
}

#[derive(Default)]
struct View {
    page: Page,
    scroll: usize,
    log_paused: bool,
    log_errors: bool,
    log_lines: Vec<String>,
}

// Use an ASCII grid for borders and hit-testing, plus single-cell, non-emoji
// glyphs in decorative labels. Nothing depends on a Nerd Font.
const TAB_ROW: usize = 2;
const BODY_TOP: usize = 4;
const GUTTER: usize = 2;
const MAX_DASHBOARD_HEIGHT: usize = 48;

struct Tab {
    page: Page,
    start: usize,
    label: String,
    selected: bool,
}

struct Layout {
    width: usize,
    height: usize,
}

impl Layout {
    fn new(cols: u16, rows: u16) -> Self {
        // Reserve the terminal's last column to avoid auto-wrapping.
        Self {
            width: usize::from(cols.saturating_sub(1)).min(100),
            // Bound intentional padding and terminal output on oversized PTYs.
            height: usize::from(rows).min(MAX_DASHBOARD_HEIGHT),
        }
    }

    fn compact(&self) -> bool {
        self.width < 14 || self.height < 7
    }

    fn inner_width(&self) -> usize {
        self.width.saturating_sub(2 * GUTTER)
    }

    fn body_rows(&self) -> usize {
        if self.compact() { 0 } else { self.height - 6 }
    }

    fn body_contains(&self, col: usize, row: usize) -> bool {
        (GUTTER..self.width.saturating_sub(GUTTER)).contains(&col)
            && (BODY_TOP..BODY_TOP + self.body_rows()).contains(&row)
    }

    fn tabs(&self, selected: Page) -> [Tab; 5] {
        let inner = self.inner_width();
        let mut cursor = GUTTER;
        Page::ALL.map(|page| {
            let number = match page {
                Page::Overview => 1,
                Page::Doctor => 2,
                Page::Help => 3,
                Page::Logs => 4,
                Page::Settings => 5,
            };
            let marker = if page == selected { '>' } else { ' ' };
            let label = if inner >= 63 || (inner >= 45 && number <= 3) {
                format!("[{marker}{number} {}]", page.title())
            } else if inner >= 25 {
                format!("[{marker}{number}]")
            } else {
                if page == selected {
                    format!(">{number}")
                } else {
                    number.to_string()
                }
            };
            let start = cursor;
            cursor += label.len() + 1;
            Tab {
                page,
                start,
                label,
                selected: page == selected,
            }
        })
    }
}

#[derive(PartialEq)]
enum Row {
    Border,
    Tabs,
    Panel { text: String, emphasis: bool },
    Plain(String),
}

impl Row {
    fn panel(text: impl Into<String>) -> Self {
        Self::Panel {
            text: text.into(),
            emphasis: false,
        }
    }

    fn heading(text: impl Into<String>) -> Self {
        Self::Panel {
            text: text.into(),
            emphasis: true,
        }
    }
}

struct Frame {
    layout: Layout,
    rows: Vec<Row>,
    tabs: Option<[Tab; 5]>,
    max_scroll: usize,
}

impl Frame {
    fn clicked_page(&self, col: usize, row: usize) -> Option<Page> {
        if row != TAB_ROW {
            return None;
        }
        self.tabs.as_ref()?.iter().find_map(|tab| {
            (tab.start..tab.start + tab.label.len())
                .contains(&col)
                .then_some(tab.page)
        })
    }
}

impl View {
    fn select(&mut self, page: Page) -> Action {
        if page == self.page {
            Action::Ignore
        } else {
            self.page = page;
            self.scroll = 0;
            Action::Redraw
        }
    }

    fn scroll_to(&mut self, target: usize, frame: &Frame) -> Action {
        let target = target.min(frame.max_scroll);
        if target == self.scroll {
            Action::Ignore
        } else {
            self.scroll = target;
            Action::Redraw
        }
    }

    fn key(&mut self, key: KeyEvent, frame: &Frame) -> Action {
        use KeyCode::{
            BackTab, Char, Down, End, Esc, Home, Left, PageDown, PageUp, Right, Tab, Up,
        };

        if key.kind == KeyEventKind::Release {
            return Action::Ignore;
        }
        match key.code {
            Esc | Char('q' | 'Q') => Action::Exit,
            Char('c' | 'C') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Exit,
            BackTab | Left => self.select(self.page.previous()),
            Tab if key.modifiers.contains(KeyModifiers::SHIFT) => self.select(self.page.previous()),
            Tab | Right => self.select(self.page.next()),
            Char('1') => self.select(Page::Overview),
            Char('2') => self.select(Page::Doctor),
            Char('3') => self.select(Page::Help),
            Char('4') => self.select(Page::Logs),
            Char('5') => self.select(Page::Settings),
            Char('p') if self.page == Page::Logs => {
                self.log_paused = !self.log_paused;
                Action::Redraw
            }
            Char('f') if self.page == Page::Logs => {
                self.log_errors = !self.log_errors;
                self.scroll = 0;
                Action::Redraw
            }
            Up => self.scroll_to(self.scroll.saturating_sub(1), frame),
            Down => self.scroll_to(self.scroll.saturating_add(1), frame),
            PageUp => self.scroll_to(self.scroll.saturating_sub(frame.layout.body_rows()), frame),
            PageDown => self.scroll_to(self.scroll.saturating_add(frame.layout.body_rows()), frame),
            Home => self.scroll_to(0, frame),
            End => self.scroll_to(frame.max_scroll, frame),
            _ => Action::Ignore,
        }
    }

    fn mouse(&mut self, mouse: MouseEvent, frame: &Frame) -> Action {
        let col = usize::from(mouse.column);
        let row = usize::from(mouse.row);
        if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
            return frame
                .clicked_page(col, row)
                .map_or(Action::Ignore, |page| self.select(page));
        }
        if !frame.layout.body_contains(col, row) {
            return Action::Ignore;
        }
        match mouse.kind {
            MouseEventKind::ScrollUp => self.scroll_to(self.scroll.saturating_sub(3), frame),
            MouseEventKind::ScrollDown => self.scroll_to(self.scroll.saturating_add(3), frame),
            _ => Action::Ignore,
        }
    }

    fn frame(&mut self, cols: u16, rows: u16, report: DoctorReport, mouse: bool) -> Frame {
        let layout = Layout::new(cols, rows);
        let mut frame = Frame {
            layout,
            rows: Vec::new(),
            tabs: None,
            max_scroll: 0,
        };
        let layout = &frame.layout;
        if layout.width == 0 || layout.height == 0 {
            self.scroll = 0;
            return frame;
        }
        if layout.compact() {
            self.scroll = 0;
            frame.rows = [
                Row::Plain(clip("q Quit | Resize", layout.width)),
                Row::Plain(clip(&format!("> {}", self.page.title()), layout.width)),
            ]
            .into_iter()
            .take(layout.height)
            .collect();
            return frame;
        }

        let inner = layout.inner_width();
        let header = if inner >= 44 {
            "✦ DotToRemote / Dashboard"
        } else {
            "✦ DotToRemote"
        };
        frame.tabs = Some(layout.tabs(self.page));
        frame.rows.extend([
            Row::Border,
            Row::heading(with_badge(header, "OFFLINE", inner)),
            Row::Tabs,
            Row::Border,
        ]);

        if self.page == Page::Logs && !self.log_paused {
            self.log_lines = crate::local_audit::lines();
        }
        let body = content(self, report, inner, mouse);
        let visible = layout.body_rows();
        frame.max_scroll = body.len().saturating_sub(visible);
        self.scroll = self.scroll.min(frame.max_scroll);
        frame.rows.extend(
            body.into_iter()
                .skip(self.scroll)
                .chain(std::iter::repeat_with(|| Row::panel("")))
                .take(visible),
        );
        let hints = if mouse && layout.width >= 75 {
            "q Quit   1-5 / Tab / Click: panel   Up/Down / Wheel: scroll"
        } else if mouse && layout.width >= 45 {
            "q Quit   1-5 / Click: panel   Wheel: scroll"
        } else if layout.width >= 36 {
            "q Quit   1-5 Tabs   Up/Down Scroll"
        } else {
            "q Quit | 1-5 Tabs"
        };
        let footer = if frame.max_scroll > 0 {
            let position = format!("{}/{}", self.scroll + 1, frame.max_scroll + 1);
            with_badge(hints, &position, layout.width)
        } else {
            clip(hints, layout.width)
        };
        frame.rows.extend([Row::Border, Row::Plain(footer)]);
        frame
    }
}

fn content(view: &View, report: DoctorReport, width: usize, mouse: bool) -> Vec<Row> {
    let page = view.page;
    let mut out = vec![Row::heading(clip(
        &page.title().to_ascii_uppercase(),
        width,
    ))];
    match page {
        Page::Overview => {
            append_text(
                &mut out,
                "Local build details and offline diagnostics.",
                width,
            );
            out.push(Row::panel(""));
            let version = format!("v{}", report.version);
            let target = format!("{} / {}", report.target_os, report.target_arch);
            append_cards(
                &mut out,
                width,
                [("⌂ RELEASE", &version), ("▪ PLATFORM", &target)],
            );
            out.push(Row::panel(""));
            out.push(Row::heading(clip("◦ SESSION", width)));
            append_text(
                &mut out,
                "No profile, listener or tunnel is opened by this dashboard.",
                width,
            );
            append_text(
                &mut out,
                "See Doctor for build facts or Help for controls.",
                width,
            );
        }
        Page::Doctor => {
            append_text(&mut out, "Build facts, not live status checks.", width);
            out.push(Row::panel(""));
            for fact in [
                format!("Version: {}", report.version),
                format!("Target: {} / {}", report.target_os, report.target_arch),
                format!("Connectivity: {}", report.connectivity_label()),
                format!(
                    "Per-Dot identity in a shared runtime: {}",
                    report.per_dot_identity_label()
                ),
            ] {
                append_text(&mut out, &fact, width);
            }
            out.push(Row::panel(""));
            append_text(&mut out, "For scripts: dotrm doctor --json", width);
        }
        Page::Logs => {
            append_text(&mut out, "Local metadata only · newest first", width);
            let mode = if view.log_paused {
                "Paused"
            } else {
                "Following"
            };
            let filter = if view.log_errors {
                "failures only"
            } else {
                "all events"
            };
            append_text(
                &mut out,
                &format!("{mode} · {filter} | p Pause / f Filter"),
                width,
            );
            let mut count = 0;
            for line in &view.log_lines {
                if !view.log_errors || !line.ends_with("| ok") {
                    append_text(&mut out, line, width);
                    count += 1;
                }
            }
            if count == 0 {
                append_text(&mut out, "No matching events", width);
            }
        }
        Page::Settings => {
            append_text(&mut out, crate::access_window::summary(), width);
            append_text(
                &mut out,
                "Owner CLI: dotrm access-preview / access-export / access-apply",
                width,
            );
            append_text(
                &mut out,
                "This dashboard does not change permissions or credentials.",
                width,
            );
        }
        Page::Help => {
            out.push(Row::heading(clip("⌘ NAVIGATION", width)));
            for hint in [
                "1–5: Overview / Doctor / Help / Logs / Settings",
                "Tab or Right: next panel",
                "Shift+Tab or Left: previous panel",
                "Up / Down: scroll one row",
                "Page Up / Page Down: scroll one screen",
                "Home / End: first / last row",
            ] {
                append_text(&mut out, hint, width);
            }
            if mouse {
                out.push(Row::panel(""));
                out.push(Row::heading(clip("⌁ POINTER", width)));
                append_text(&mut out, "Click a tab to open it.", width);
                append_text(&mut out, "Wheel over the panel to scroll.", width);
            }
            out.push(Row::panel(""));
            out.push(Row::heading(clip("⎋ EXIT", width)));
            append_text(&mut out, "q, Esc or Ctrl+C: quit", width);
        }
    }
    out
}

fn append_text(out: &mut Vec<Row>, text: &str, width: usize) {
    out.extend(wrap(text, width).into_iter().map(Row::panel));
}

fn append_cards(out: &mut Vec<Row>, width: usize, cards: [(&str, &str); 2]) {
    if width >= 56 {
        let left = (width - 2) / 2;
        let right = width - 2 - left;
        let [a, b] = cards;
        let [a1, a2, a3] = card(left, a);
        let [b1, b2, b3] = card(right, b);
        out.extend([
            Row::heading(format!("{a1}  {b1}")),
            Row::panel(format!("{a2}  {b2}")),
            Row::heading(format!("{a3}  {b3}")),
        ]);
    } else if width >= 24 {
        for (title, value) in cards {
            let fact = format!("{title}: {value}");
            if cell_count(&fact) <= width {
                out.push(Row::panel(fact));
            } else {
                out.push(Row::heading(clip(title, width)));
                append_text(out, value, width);
            }
        }
    } else {
        for (title, value) in cards {
            out.push(Row::heading(clip(title, width)));
            append_text(out, value, width);
        }
    }
}

// Build facts can be wider than a terminal cell budget; Doctor always wraps the
// complete values. Keep the overview cards short and even in a two-column grid.
fn card(width: usize, (title, value): (&str, &str)) -> [String; 3] {
    let title = format!("-- {title} ");
    let line = "-".repeat(width - 2);
    let value_width = width - 4;
    let value = clip(value, value_width);
    [
        format!("+{title}{}+", "-".repeat(width - 2 - cell_count(&title))),
        format!("| {value:value_width$} |"),
        format!("+{line}+"),
    ]
}

fn with_badge(left: &str, badge: &str, width: usize) -> String {
    let badge_width = cell_count(badge);
    let left_width = cell_count(left);
    if left_width + badge_width + 2 <= width {
        format!(
            "{left}{}{badge}",
            " ".repeat(width - left_width - badge_width)
        )
    } else if width >= badge_width + 6 {
        let left_width = width - badge_width - 2;
        format!("{}  {badge}", clip(left, left_width))
    } else {
        clip(left, width)
    }
}

// Labels contain ASCII and known single-cell glyphs; count chars instead of
// slicing UTF-8 by byte index. All wrapping uses a scalar boundary.
fn cell_count(text: &str) -> usize {
    text.chars().count()
}

fn wrap(body: &str, width: usize) -> Vec<&str> {
    if width == 0 {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for mut line in body.lines() {
        while let Some((edge, _)) = line.char_indices().nth(width) {
            let boundary = if line.as_bytes()[edge] == b' ' {
                edge
            } else {
                line[..edge]
                    .rfind(' ')
                    .filter(|&index| index != 0)
                    .unwrap_or(edge)
            };
            rows.push(&line[..boundary]);
            line = line[boundary..].trim_start_matches(' ');
        }
        rows.push(line);
    }
    rows
}

fn clip(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

fn draw(output: &mut impl Write, frame: &Frame, accent: Option<Color>) -> io::Result<()> {
    queue!(output, MoveTo(0, 0), Clear(ClearType::All))?;
    let width = frame.layout.inner_width();
    for (index, row) in frame.rows.iter().enumerate() {
        queue!(output, MoveTo(0, index as u16))?;
        match row {
            Row::Border => colored(
                output,
                &format!("+{}+", "-".repeat(frame.layout.width - 2)),
                accent,
            )?,
            Row::Tabs => {
                let Some(tabs) = &frame.tabs else { continue };
                colored(output, "|", accent)?;
                queue!(output, Print(" "))?;
                let mut end = GUTTER;
                for tab in tabs {
                    if tab.start != end {
                        queue!(output, Print(" "))?;
                    }
                    if let Some(accent) = accent.filter(|_| tab.selected) {
                        queue!(
                            output,
                            SetForegroundColor(Color::Black),
                            SetBackgroundColor(accent),
                            Print(&tab.label),
                            ResetColor
                        )?;
                    } else {
                        queue!(output, Print(&tab.label))?;
                    }
                    end = tab.start + tab.label.len();
                }
                queue!(output, Print(" ".repeat(width + GUTTER + 1 - end)))?;
                colored(output, "|", accent)?;
            }
            Row::Panel { text, emphasis } => {
                colored(output, "|", accent)?;
                colored(
                    output,
                    &format!(" {text:width$} "),
                    accent.filter(|_| *emphasis),
                )?;
                colored(output, "|", accent)?;
            }
            Row::Plain(text) => queue!(output, Print(text))?,
        }
    }
    output.flush()
}

fn colored(output: &mut impl Write, text: &str, accent: Option<Color>) -> io::Result<()> {
    if let Some(accent) = accent {
        queue!(
            output,
            SetForegroundColor(accent),
            SetBackgroundColor(Color::Black),
            Print(text),
            ResetColor
        )
    } else {
        queue!(output, Print(text))
    }
}

fn event_loop(
    output: &mut impl Write,
    report: DoctorReport,
    accent: Option<Color>,
    mouse: bool,
) -> io::Result<()> {
    let mut view = View::default();
    let (mut cols, mut rows) = crossterm::terminal::size()?;
    let mut frame = view.frame(cols, rows, report, mouse);
    draw(output, &frame, accent)?;
    loop {
        if (view.page == Page::Settings || (view.page == Page::Logs && !view.log_paused))
            && !event::poll(std::time::Duration::from_millis(500))?
        {
            let updated = view.frame(cols, rows, report, mouse);
            if updated.rows != frame.rows {
                frame = updated;
                draw(output, &frame, accent)?;
            }
            continue;
        }
        let action = match event::read()? {
            Event::Key(key) => view.key(key, &frame),
            Event::Mouse(pointer) if mouse => view.mouse(pointer, &frame),
            Event::Resize(width, height) => {
                (cols, rows) = (width, height);
                Action::Redraw
            }
            _ => Action::Ignore,
        };
        match action {
            Action::Ignore => {}
            Action::Redraw => {
                frame = view.frame(cols, rows, report, mouse);
                draw(output, &frame, accent)?;
            }
            Action::Exit => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OFFLINE_DOCTOR;

    fn mouse(kind: MouseEventKind, column: usize, row: usize) -> MouseEvent {
        MouseEvent {
            kind,
            column: column as u16,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn dashboard_wraps_and_never_draws_into_last_column() {
        let mut view = View::default();
        for page in Page::ALL {
            view.page = page;
            for cols in 0..=130 {
                for rows in [0, 1, 2, 5, 6, 7, 10, 24] {
                    let frame = view.frame(cols, rows, OFFLINE_DOCTOR, true);
                    assert!(frame.rows.len() <= usize::from(rows));
                    assert!(frame.layout.width <= usize::from(cols.saturating_sub(1)));
                    for row in &frame.rows {
                        match row {
                            Row::Border => assert!(frame.layout.width >= 14),
                            Row::Tabs => {
                                let last = frame.tabs.as_ref().unwrap().last().unwrap();
                                assert!(
                                    last.start + last.label.len() <= frame.layout.width - GUTTER
                                );
                            }
                            Row::Panel { text, .. } => {
                                assert!(cell_count(text) <= frame.layout.inner_width(), "{text}");
                            }
                            Row::Plain(text) => {
                                assert!(cell_count(text) <= frame.layout.width, "{text}");
                            }
                        }
                    }
                }
            }
        }

        view.page = Page::Doctor;
        let narrow = view.frame(24, 24, OFFLINE_DOCTOR, true);
        let lines = narrow
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Panel { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let content = lines.join(" ");
        assert!(content.contains("Connectivity: not checked"), "{content}");
        assert!(
            content.contains("Per-Dot identity in a shared runtime: not supported"),
            "{content}"
        );
        assert_eq!(clip("✦ label", 1), "✦");
        assert_eq!(wrap("✦ panel", 3), ["✦", "pan", "el"]);
    }

    #[test]
    fn a_very_large_pty_keeps_rendering_and_pointer_area_bounded() {
        let mut view = View::default();
        let frame = view.frame(u16::MAX, u16::MAX, OFFLINE_DOCTOR, true);
        assert_eq!(frame.layout.width, 100);
        assert_eq!(frame.rows.len(), MAX_DASHBOARD_HEIGHT);
        assert!(frame.layout.body_contains(GUTTER, MAX_DASHBOARD_HEIGHT - 3));
        assert!(!frame.layout.body_contains(GUTTER, MAX_DASHBOARD_HEIGHT - 2));
        let mut bytes = Vec::new();
        draw(&mut bytes, &frame, None).unwrap();
        assert!(bytes.len() < 6_000, "oversized redraw: {}", bytes.len());
    }

    #[test]
    fn keyboard_focus_and_exit_without_terminal_io() {
        let mut view = View::default();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let frame = view.frame(64, 10, OFFLINE_DOCTOR, true);
        assert_eq!(view.key(key(KeyCode::Tab), &frame), Action::Redraw);
        assert_eq!(view.page, Page::Doctor);
        assert_eq!(view.key(key(KeyCode::Char('3')), &frame), Action::Redraw);
        assert_eq!(view.page, Page::Help);
        let frame = view.frame(64, 10, OFFLINE_DOCTOR, true);
        assert_eq!(view.key(key(KeyCode::PageDown), &frame), Action::Redraw);
        assert_eq!(view.scroll, frame.layout.body_rows());
        assert_eq!(view.key(key(KeyCode::End), &frame), Action::Redraw);
        assert_eq!(view.scroll, frame.max_scroll);
        assert_eq!(view.key(key(KeyCode::Home), &frame), Action::Redraw);
        assert_eq!(view.scroll, 0);
        assert_eq!(view.key(key(KeyCode::BackTab), &frame), Action::Redraw);
        assert_eq!(view.page, Page::Doctor);
        assert_eq!(
            view.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT), &frame),
            Action::Redraw
        );
        assert_eq!(view.page, Page::Overview);
        assert_eq!(
            view.key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &frame
            ),
            Action::Exit
        );
        assert_eq!(view.key(key(KeyCode::Esc), &frame), Action::Exit);
        assert_eq!(view.key(key(KeyCode::Char('q')), &frame), Action::Exit);
        assert_eq!(view.key(key(KeyCode::Char('x')), &frame), Action::Ignore);
        let mut release = key(KeyCode::Char('q'));
        release.kind = KeyEventKind::Release;
        assert_eq!(view.key(release, &frame), Action::Ignore);
    }

    #[test]
    fn tabs_are_hit_only_where_drawn_and_work_after_resize() {
        let mut view = View::default();
        for width in [15, 24, 64, 96] {
            let frame = view.frame(width, 10, OFFLINE_DOCTOR, true);
            let tabs = frame.tabs.as_ref().unwrap();
            for tab in tabs {
                assert_eq!(frame.clicked_page(tab.start, TAB_ROW), Some(tab.page));
                assert_eq!(
                    frame.clicked_page(tab.start + tab.label.len() - 1, TAB_ROW),
                    Some(tab.page)
                );
                assert_eq!(
                    frame.clicked_page(tab.start + tab.label.len(), TAB_ROW),
                    None
                );
                assert_eq!(frame.clicked_page(tab.start, TAB_ROW + 1), None);
            }
            let help = tabs[2].start;
            assert_eq!(
                view.mouse(
                    mouse(MouseEventKind::Up(MouseButton::Left), help, TAB_ROW),
                    &frame
                ),
                Action::Ignore
            );
            assert_eq!(
                view.mouse(
                    mouse(MouseEventKind::Drag(MouseButton::Left), help, TAB_ROW),
                    &frame
                ),
                Action::Ignore
            );
            assert_eq!(
                view.mouse(
                    mouse(MouseEventKind::Down(MouseButton::Right), help, TAB_ROW),
                    &frame
                ),
                Action::Ignore
            );
            assert_eq!(
                view.mouse(
                    mouse(MouseEventKind::Down(MouseButton::Left), help, TAB_ROW),
                    &frame
                ),
                Action::Redraw
            );
            assert_eq!(view.page, Page::Help);
            view.select(Page::Overview);
        }
        let small = view.frame(8, 5, OFFLINE_DOCTOR, true);
        assert!(small.tabs.is_none());
        assert_eq!(small.clicked_page(2, TAB_ROW), None);
    }

    #[test]
    fn pointer_scroll_is_bounded_to_body_and_resize_clamps_offset() {
        let mut view = View {
            page: Page::Help,
            scroll: 0,
            ..View::default()
        };
        let frame = view.frame(64, 10, OFFLINE_DOCTOR, true);
        assert_eq!(
            view.mouse(mouse(MouseEventKind::ScrollDown, GUTTER, TAB_ROW), &frame),
            Action::Ignore
        );
        assert_eq!(
            view.mouse(mouse(MouseEventKind::ScrollDown, 0, BODY_TOP), &frame),
            Action::Ignore
        );
        assert_eq!(
            view.mouse(mouse(MouseEventKind::ScrollDown, GUTTER, BODY_TOP), &frame),
            Action::Redraw
        );
        assert_eq!(view.scroll, 3);
        for _ in 0..20 {
            view.mouse(mouse(MouseEventKind::ScrollDown, GUTTER, BODY_TOP), &frame);
        }
        assert_eq!(view.scroll, frame.max_scroll);
        assert_eq!(
            view.mouse(mouse(MouseEventKind::ScrollDown, GUTTER, BODY_TOP), &frame),
            Action::Ignore
        );
        let large = view.frame(80, 30, OFFLINE_DOCTOR, true);
        assert_eq!(view.scroll, 0);
        assert!(matches!(&large.rows[BODY_TOP], Row::Panel {text, ..} if text == "HELP"));
    }

    #[test]
    fn monochrome_keeps_visible_selection_without_color_sequences() {
        let mut view = View::default();
        let frame = view.frame(80, 24, OFFLINE_DOCTOR, true);
        let mut bytes = Vec::new();
        draw(&mut bytes, &frame, None).unwrap();
        let snapshot = String::from_utf8(bytes).unwrap();
        assert!(snapshot.contains("[>1 Overview]"), "{snapshot}");
        assert!(snapshot.contains("OFFLINE"));
        assert!(snapshot.contains("⌂ RELEASE"));
        assert!(!snapshot.contains("\x1b[0m"));
        assert!(!snapshot.contains("\x1b[38;"));
    }
}
