//! Zero-dependency `cargo-pretty`-style inline TUI progress renderer for
//! `zenko-browser --install-desktop` and `--uninstall-desktop`.
//!
//! Renders a live multi-step inline viewport (braille spinner, smooth 60/30/10
//! progress bar, per-step elapsed timers, checkmarks, and a summary card) when
//! attached to an interactive TTY, and cleanly falls back to machine-readable JSON
//! when stdout is piped or `--json` is requested.

#![cfg(target_os = "linux")]

use serde_json::Value;
use std::io::{self, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use zenko_browser_core::{
    BrowserThemeColors, ZBROWSER_APP_NAME, ZBROWSER_TUI_BAR_WIDTH, ZBROWSER_TUI_SPINNER_FRAME_MS,
    ZBROWSER_TUI_SPINNER_FRAMES, parse_hex_rgb,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepPhase {
    Pending,
    Running { started_at: Instant, detail: String },
    Done { elapsed_ms: u128, detail: String },
    Skipped { detail: String },
    Failed { detail: String },
}

#[derive(Debug, Clone)]
pub enum TuiStepEvent {
    Start { index: usize, detail: String },
    Done { index: usize, detail: String },
    Skip { index: usize, detail: String },
    Fail { index: usize, detail: String },
}

enum WorkerMsg {
    Step(TuiStepEvent),
    Finished(Result<Value, String>),
}

/// Returns `true` when stdout is an interactive color-capable terminal.
pub fn is_interactive_tty() -> bool {
    // SAFETY: `libc::isatty` is thread-safe and inspects only the file descriptor.
    let tty = unsafe { libc::isatty(libc::STDOUT_FILENO) != 0 };
    if !tty {
        return false;
    }
    !matches!(std::env::var("TERM").as_deref(), Ok("dumb"))
}

fn use_ansi_color() -> bool {
    std::env::var_os("NO_COLOR").is_none()
}

fn fg_rgb(hex: &str, fallback: (u8, u8, u8), color: bool) -> String {
    if !color {
        return String::new();
    }
    let (r, g, b) = parse_hex_rgb(hex).unwrap_or(fallback);
    format!("\x1b[38;2;{r};{g};{b}m")
}

struct CursorGuard {
    active: bool,
}

impl CursorGuard {
    fn hide() -> Self {
        let mut out = io::stdout();
        let _ = write!(out, "\x1b[?25l");
        let _ = out.flush();
        Self { active: true }
    }
}

impl Drop for CursorGuard {
    fn drop(&mut self) {
        if self.active {
            let mut out = io::stdout();
            let _ = write!(out, "\x1b[?25h\x1b[0m");
            let _ = out.flush();
            self.active = false;
        }
    }
}

/// Formats a smooth `cargo-pretty`-style progress bar (`━` filled, `╸` active tip, `─` track).
pub fn format_progress_bar(
    completed: usize,
    total: usize,
    width: usize,
    accent_ansi: &str,
    track_ansi: &str,
    reset_ansi: &str,
) -> String {
    let safe_total = total.max(1);
    let clamped = completed.min(safe_total);
    let filled = (clamped * width) / safe_total;
    let has_head = filled < width && clamped < safe_total;
    let remaining = width.saturating_sub(filled + usize::from(has_head));

    let mut out = String::with_capacity(width * 4 + 32);
    if !accent_ansi.is_empty() {
        out.push_str(accent_ansi);
    }
    for _ in 0..filled {
        out.push('━');
    }
    if has_head {
        out.push('╸');
    }
    if !track_ansi.is_empty() {
        out.push_str(track_ansi);
    }
    for _ in 0..remaining {
        out.push('─');
    }
    if !reset_ansi.is_empty() {
        out.push_str(reset_ansi);
    }
    out
}

/// Renders one complete inline TUI frame (header + progress bar + step list) into lines.
pub fn render_tui_frame_lines(
    title: &str,
    version: &str,
    labels: &[&str],
    phases: &[StepPhase],
    frame_tick: usize,
    total_elapsed: Duration,
    theme: &BrowserThemeColors,
    color: bool,
) -> Vec<String> {
    let accent = fg_rgb(&theme.accent, (234, 88, 41), color);
    let text = fg_rgb(&theme.text, (245, 245, 246), color);
    let muted = fg_rgb(&theme.muted, (161, 161, 170), color);
    let border = fg_rgb(&theme.border, (38, 38, 43), color);
    let bold = match color {
        true => "\x1b[1m",
        false => "",
    };
    let reset = match color {
        true => "\x1b[0m",
        false => "",
    };

    let total = labels.len().max(1);
    let completed = phases
        .iter()
        .filter(|p| matches!(p, StepPhase::Done { .. } | StepPhase::Skipped { .. }))
        .count();
    let pct = (completed * 100) / total;
    let spinner = ZBROWSER_TUI_SPINNER_FRAMES[frame_tick % ZBROWSER_TUI_SPINNER_FRAMES.len()];
    let all_done = completed >= labels.len();
    let any_failed = phases.iter().any(|p| matches!(p, StepPhase::Failed { .. }));

    let header_glyph = match (any_failed, all_done) {
        (true, _) => "✗",
        (false, true) => "✓",
        (false, false) => spinner,
    };

    let bar = format_progress_bar(
        completed,
        total,
        ZBROWSER_TUI_BAR_WIDTH,
        &accent,
        &border,
        reset,
    );

    let mut lines = Vec::with_capacity(labels.len() + 3);
    lines.push(format!(
        " {accent}{bold}{header_glyph}{reset} {bold}{text}{ZBROWSER_APP_NAME} v{version}{reset} {muted}· {title}{reset}  {muted}{:.2}s{reset}",
        total_elapsed.as_secs_f64()
    ));
    lines.push(format!(
        "   {bar}  {bold}{text}{pct:>3}%{reset} {muted}[{completed}/{total}]{reset}"
    ));

    for (idx, label) in labels.iter().enumerate() {
        let phase = phases.get(idx).unwrap_or(&StepPhase::Pending);
        let row = match phase {
            StepPhase::Pending => format!("   {border}○{reset} {muted}{label}{reset}"),
            StepPhase::Running { started_at, detail } => {
                let secs = started_at.elapsed().as_secs_f64();
                let suffix = match detail.is_empty() {
                    true => String::new(),
                    false => format!(" {muted}({detail}){reset}"),
                };
                format!(
                    "   {accent}{bold}{spinner}{reset} {bold}{text}{label}{reset}{suffix}  {accent}{secs:.2}s{reset}"
                )
            }
            StepPhase::Done { elapsed_ms, detail } => {
                let suffix = match detail.is_empty() {
                    true => String::new(),
                    false => format!(" {muted}→ {detail}{reset}"),
                };
                format!(
                    "   {accent}✓{reset} {text}{label}{reset}{suffix}  {muted}{elapsed_ms}ms{reset}"
                )
            }
            StepPhase::Skipped { detail } => {
                let suffix = match detail.is_empty() {
                    true => String::new(),
                    false => format!(" {muted}({detail}){reset}"),
                };
                format!("   {muted}– {label}{suffix}{reset}")
            }
            StepPhase::Failed { detail } => {
                format!("   {accent}{bold}✗{reset} {bold}{text}{label}{reset} {muted}({detail}){reset}")
            }
        };
        lines.push(row);
    }

    lines
}

fn draw_inline_frame(lines: &[String], prev_line_count: usize) {
    let mut out = io::stdout();
    if prev_line_count > 0 {
        let _ = write!(out, "\x1b[{prev_line_count}A\r\x1b[J");
    }
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
}

/// Runs a multi-step desktop install/uninstall operation on a background thread while animating
/// a `cargo-pretty`-style inline TUI on stdout. Falls back to quiet execution when non-TTY.
pub fn run_animated_steps<F>(
    title: &str,
    version: &str,
    step_labels: &'static [&'static str],
    theme: &BrowserThemeColors,
    work: F,
) -> Result<Value, String>
where
    F: FnOnce(Box<dyn Fn(TuiStepEvent) + Send + Sync>) -> Result<Value, String> + Send + 'static,
{
    let color = use_ansi_color();
    let _cursor = CursorGuard::hide();
    let (tx, rx) = mpsc::channel::<WorkerMsg>();

    let tx_step = tx.clone();
    let handle = thread::spawn(move || {
        let reporter = Box::new(move |ev: TuiStepEvent| {
            let _ = tx_step.send(WorkerMsg::Step(ev));
        });
        let res = work(reporter);
        let _ = tx.send(WorkerMsg::Finished(res));
    });

    let started = Instant::now();
    let mut phases: Vec<StepPhase> = vec![StepPhase::Pending; step_labels.len()];
    let mut tick: usize = 0;
    let mut prev_lines: usize = 0;
    let frame_dur = Duration::from_millis(ZBROWSER_TUI_SPINNER_FRAME_MS);
    let mut final_result: Option<Result<Value, String>> = None;

    loop {
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::Step(ev) => apply_step_event(&mut phases, ev),
                WorkerMsg::Finished(res) => final_result = Some(res),
            }
        }

        let lines = render_tui_frame_lines(
            title,
            version,
            step_labels,
            &phases,
            tick,
            started.elapsed(),
            theme,
            color,
        );
        draw_inline_frame(&lines, prev_lines);
        prev_lines = lines.len();

        if let Some(res) = final_result {
            let _ = handle.join();
            print_summary_card(title, &res, theme, color);
            return res;
        }

        match rx.recv_timeout(frame_dur) {
            Ok(WorkerMsg::Step(ev)) => apply_step_event(&mut phases, ev),
            Ok(WorkerMsg::Finished(res)) => final_result = Some(res),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = handle.join();
                return Err("installer worker terminated unexpectedly".into());
            }
        }
        tick = tick.wrapping_add(1);
    }
}

fn apply_step_event(phases: &mut [StepPhase], ev: TuiStepEvent) {
    match ev {
        TuiStepEvent::Start { index, detail } => {
            if let Some(slot) = phases.get_mut(index) {
                *slot = StepPhase::Running {
                    started_at: Instant::now(),
                    detail,
                };
            }
        }
        TuiStepEvent::Done { index, detail } => {
            if let Some(slot) = phases.get_mut(index) {
                let elapsed_ms = match slot {
                    StepPhase::Running { started_at, .. } => started_at.elapsed().as_millis(),
                    _ => 0,
                };
                *slot = StepPhase::Done { elapsed_ms, detail };
            }
        }
        TuiStepEvent::Skip { index, detail } => {
            if let Some(slot) = phases.get_mut(index) {
                *slot = StepPhase::Skipped { detail };
            }
        }
        TuiStepEvent::Fail { index, detail } => {
            if let Some(slot) = phases.get_mut(index) {
                *slot = StepPhase::Failed { detail };
            }
        }
    }
}

fn print_summary_card(title: &str, res: &Result<Value, String>, theme: &BrowserThemeColors, color: bool) {
    let accent = fg_rgb(&theme.accent, (234, 88, 41), color);
    let text = fg_rgb(&theme.text, (245, 245, 246), color);
    let muted = fg_rgb(&theme.muted, (161, 161, 170), color);
    let border = fg_rgb(&theme.border, (38, 38, 43), color);
    let bold = match color {
        true => "\x1b[1m",
        false => "",
    };
    let reset = match color {
        true => "\x1b[0m",
        false => "",
    };

    let mut out = io::stdout();
    match res {
        Ok(report) => {
            let _ = writeln!(out, "   {border}────────────────────────────────────────────────{reset}");
            if let Some(bin) = report.get("binary_path").and_then(Value::as_str) {
                let _ = writeln!(out, "   {muted}Binary   {reset} {text}{bin}{reset}");
            }
            if let Some(desktop) = report.get("desktop_file").and_then(Value::as_str) {
                let _ = writeln!(out, "   {muted}Launcher {reset} {text}{desktop}{reset}");
            }
            if let Some(icon) = report.get("icon_path").and_then(Value::as_str) {
                let _ = writeln!(out, "   {muted}Icon     {reset} {text}{icon}{reset}");
            }
            if let Some(removed) = report.get("removed").and_then(Value::as_array) {
                let _ = writeln!(
                    out,
                    "   {muted}Removed  {reset} {text}{} item(s) (user data & vault preserved){reset}",
                    removed.len()
                );
            } else {
                let _ = writeln!(
                    out,
                    "   {accent}{bold}Ready{reset}     {muted}Run{reset} {bold}{text}zenko-browser{reset} {muted}or launch from your app menu.{reset}"
                );
            }
        }
        Err(err) => {
            let _ = writeln!(out, "   {accent}{bold}Failed{reset} {muted}({title}):{reset} {text}{err}{reset}");
        }
    }
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_bar_and_frame_renderer_format_60_30_10_tui_lines() {
        let bar_half = format_progress_bar(3, 6, 10, "", "", "");
        assert_eq!(bar_half.chars().count(), 10);
        assert!(bar_half.starts_with("━━━━━╸"));

        let bar_full = format_progress_bar(6, 6, 10, "", "", "");
        assert_eq!(bar_full, "━━━━━━━━━━");

        let labels = &["Step A", "Step B", "Step C"];
        let phases = vec![
            StepPhase::Done {
                elapsed_ms: 12,
                detail: "/tmp/bin".into(),
            },
            StepPhase::Running {
                started_at: Instant::now(),
                detail: "writing".into(),
            },
            StepPhase::Pending,
        ];
        let theme = BrowserThemeColors::default();
        let plain = render_tui_frame_lines(
            "Installing Desktop App",
            "0.1.1",
            labels,
            &phases,
            2,
            Duration::from_millis(150),
            &theme,
            false,
        );
        assert_eq!(plain.len(), 5);
        assert!(plain[0].contains("Zenko Browser v0.1.1"));
        assert!(plain[1].contains("33%") && plain[1].contains("[1/3]"));
        assert!(plain[2].contains("✓ Step A → /tmp/bin"));
        assert!(plain[3].contains("Step B (writing)"));
        assert!(plain[4].contains("○ Step C"));

        // Color mode injects Zenko Vermilion `#ea5829` (234;88;41)
        let colored = render_tui_frame_lines(
            "Installing Desktop App",
            "0.1.1",
            labels,
            &phases,
            0,
            Duration::from_millis(50),
            &theme,
            true,
        );
        assert!(colored[0].contains("\x1b[38;2;234;88;41m"));
    }
}
