// src/tui.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use crate::App;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;

const TUI_REPO: &str = "xrejenx/HorizonTUI-Unofficial";
const TUI_VERSION_FILE: &str = ".version.txt";
const USER_AGENT: &str = "horizon-tui-updater/1.0";

// ─────────────────────────────────────────────────────────────
// Boot phases
// ─────────────────────────────────────────────────────────────
#[derive(PartialEq, Clone, Copy)]
pub enum BootPhase {
    InstallDeps,
    TuiUpdate,
    LauncherUpdate,
    LauncherLocate,
}

pub struct BootState {
    pub phase: BootPhase,
    pub progress: f64,
    pub status: String,
    // Launcher locate
    pub found_paths: Vec<PathBuf>,
    pub selected_path: usize,
    pub input_mode: bool,
    pub input_buffer: String,
    // Dependency install
    pub custom_pkg_cmd: Option<String>,
}

impl Default for BootState {
    fn default() -> Self {
        Self {
            phase: BootPhase::InstallDeps,
            progress: 0.0,
            status: "Checking dependencies…".into(),
            found_paths: Vec::new(),
            selected_path: 0,
            input_mode: false,
            input_buffer: String::new(),
            custom_pkg_cmd: None,
        }
    }
}

// ─────────────────────────────────────────────────────────────
// Draw
// ─────────────────────────────────────────────────────────────
pub fn draw(f: &mut Frame, state: &BootState) {
    let area = f.area();
    let popup = centered_rect(60, 24, area);
    f.render_widget(Clear, popup);

    let title = match state.phase {
        BootPhase::InstallDeps => " Installing Dependencies ",
        BootPhase::TuiUpdate => " Updating Horizon TUI ",
        BootPhase::LauncherUpdate => " Updating Horizon Launcher ",
        BootPhase::LauncherLocate => " Horizon Launcher Location ",
    };

    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    match state.phase {
        BootPhase::InstallDeps | BootPhase::TuiUpdate | BootPhase::LauncherUpdate => {
            draw_progress(f, inner, state);
        }
        BootPhase::LauncherLocate => {
            draw_locate(f, inner, state);
        }
    }
}

fn draw_progress(f: &mut Frame, area: Rect, state: &BootState) {
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .split(area);

    let status = Paragraph::new(state.status.clone())
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Yellow));
    f.render_widget(status, chunks[1]);

    let percent = Paragraph::new(format!("{:.0}%", state.progress))
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD));
    f.render_widget(percent, chunks[3]);
}

fn draw_locate(f: &mut Frame, area: Rect, state: &BootState) {
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);

    // Status line
    let status = if state.input_mode {
        "Enter path to horizon-launcher"
    } else {
        "Found launcher(s)"
    };
    f.render_widget(
        Paragraph::new(status).alignment(Alignment::Center),
        chunks[1],
    );

    if state.input_mode {
        // Input mode
        let input_block = Block::default().borders(Borders::ALL);
        let input_area = chunks[3];
        let inner = input_block.inner(input_area);
        f.render_widget(input_block, input_area);
        let input = Paragraph::new(state.input_buffer.clone())
            .style(Style::default().fg(Color::White));
        f.render_widget(input, inner);
    } else {
        // List of found paths
        let items: Vec<ListItem> = state
            .found_paths
            .iter()
            .map(|p| ListItem::new(p.to_string_lossy().to_string()))
            .collect();
        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol(">> ");
        let mut list_state = ListState::default();
        list_state.select(Some(state.selected_path));
        f.render_stateful_widget(list, chunks[3], &mut list_state);
    }

    // Buttons (Browse / Cancel or Done)
    let button_text = if state.input_mode {
        "[Done]"
    } else {
        "[Browse]  [Cancel]"
    };
    f.render_widget(
        Paragraph::new(button_text).alignment(Alignment::Center),
        chunks[5],
    );
}

// ─────────────────────────────────────────────────────────────
// Run boot sequence
// ─────────────────────────────────────────────────────────────
pub fn run_boot<F>(app: &mut App, mut redraw: F)
where
    F: FnMut(&App),
{
    let mut state = BootState::default();

    // Phase 1: dependencies
    install_dependencies(&mut state, &mut app, &mut redraw);
    if state.custom_pkg_cmd.is_some() {
        // User must enter a custom command
        return; // handled in event loop
    }

    // Phase 2: TUI update
    state.phase = BootPhase::TuiUpdate;
    state.progress = 0.0;
    state.status = "Checking TUI update…".into();
    redraw(app);
    update_tui(&mut state, &mut app, &mut redraw);

    // Phase 3: Launcher update
    state.phase = BootPhase::LauncherUpdate;
    state.progress = 0.0;
    state.status = "Checking Launcher update…".into();
    redraw(app);
    update_launcher(&mut state, &mut app, &mut redraw);

    // Phase 4: Locate launcher
    state.phase = BootPhase::LauncherLocate;
    state.progress = 100.0;
    state.status = "Locating horizon-launcher…".into();
    redraw(app);
    if let Some(path) = locate_launcher(&mut state, &mut app, &mut redraw) {
        app.launcher_path = Some(path);
    } else {
        // User cancelled – app will exit
        return;
    }

    // Signal completion
    state.progress = 100.0;
    state.status = "Ready".into();
    redraw(app);
    std::thread::sleep(std::time::Duration::from_millis(600));
}

// ─────────────────────────────────────────────────────────────
// Phase implementations
// ─────────────────────────────────────────────────────────────
fn install_dependencies<F>(state: &mut BootState, app: &mut App, redraw: &mut F)
where
    F: FnMut(&App),
{
    if !cfg!(target_os = "linux") {
        state.progress = 100.0;
        return;
    }

    let pkg_mgrs: &[(&str, &str)] = &[
        ("apt", "apt-get install -y"),
        ("dnf", "dnf install -y"),
        ("pacman", "pacman -S --noconfirm --needed"),
        ("zypper", "zypper install -y"),
        ("apk", "apk add"),
        ("xbps-install", "xbps-install -y"),
        ("emerge", "emerge --noreplace"),
    ];

    for (bin, cmd) in pkg_mgrs {
        if Command::new("which").arg(bin).output().is_ok() {
            state.status = format!("Installing dependencies via {}…", bin);
            redraw(app);
            let status = Command::new("sh")
                .arg("-c")
                .arg(format!("{} curl git unzip jq", cmd))
                .status();
            match status {
                Ok(s) if s.success() => {
                    state.progress = 100.0;
                    return;
                }
                _ => continue,
            }
        }
    }

    // No package manager found – ask user
    state.status = "No package manager found. Enter command to install curl git unzip jq:".into();
    state.input_mode = true;
    redraw(app);
    // The event loop will fill `state.custom_pkg_cmd` and call `run_custom_install`.
}

pub fn run_custom_install<F>(state: &mut BootState, app: &mut App, redraw: &mut F)
where
    F: FnMut(&App),
{
    if let Some(cmd) = &state.custom_pkg_cmd {
        state.status = "Running custom install…".into();
        redraw(app);
        let _ = Command::new("sh").arg("-c").arg(cmd).status();
        state.progress = 100.0;
        state.custom_pkg_cmd = None;
        state.input_mode = false;
    }
}

fn update_tui<F>(state: &mut BootState, app: &mut App, redraw: &mut F)
where
    F: FnMut(&App),
{
    let local = read_tui_version();
    match fetch_latest_tui_version() {
        Ok(remote) if remote != local => {
            state.status = format!("Downloading TUI {}…", remote);
            redraw(app);
            match download_tui(&remote, |pct, msg| {
                state.progress = pct;
                state.status = msg;
                redraw(app);
            }) {
                Ok(()) => {
                    write_tui_version(&remote);
                    state.status = format!("TUI updated to {}", remote);
                }
                Err(e) => state.status = format!("TUI update failed: {}", e),
            }
        }
        _ => state.status = "TUI is up-to-date".into(),
    }
    state.progress = 100.0;
    redraw(app);
}

fn update_launcher<F>(state: &mut BootState, app: &mut App, redraw: &mut F)
where
    F: FnMut(&App),
{
    let exe = launcher_path();
    let check = Command::new(&exe).args(["update", "--check"]).output();
    match check {
        Ok(out) => {
            let txt = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if txt.to_lowercase().contains("up to date") {
                state.status = "Launcher is up-to-date".into();
            } else {
                state.status = "Updating launcher…".into();
                redraw(app);
                let _ = Command::new(&exe).args(["update"]).status();
                state.status = "Launcher updated".into();
            }
        }
        Err(e) => state.status = format!("Launcher check failed: {}", e),
    }
    state.progress = 100.0;
    redraw(app);
}

fn locate_launcher<F>(state: &mut BootState, app: &mut App, redraw: &mut F) -> Option<PathBuf>
where
    F: FnMut(&App),
{
    // Search common paths
    let found = search_for_launcher();
    if !found.is_empty() {
        state.found_paths = found;
        state.selected_path = 0;
        redraw(app);
        // The event loop will handle selection and eventually return the chosen path.
        // For the blocking version we wait until `state.found_paths` is empty or a selection is made.
        // This function is called once; the event loop manages the rest.
        None
    } else {
        // No launcher found – ask for manual input
        state.input_mode = true;
        state.status = "No launcher found. Enter path:".into();
        redraw(app);
        None
    }
}

// ─────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────
fn centered_rect(px: u16, py: u16, r: Rect) -> Rect {
    let v = Layout::vertical([
        Constraint::Percentage((100 - py) / 2),
        Constraint::Percentage(py),
        Constraint::Percentage((100 - py) / 2),
    ])
    .split(r);
    Layout::horizontal([
        Constraint::Percentage((100 - px) / 2),
        Constraint::Percentage(px),
        Constraint::Percentage((100 - px) / 2),
    ])
    .split(v[1])[1]
}

fn launcher_path() -> PathBuf {
    if cfg!(target_os = "windows") {
        let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
        PathBuf::from(base)
            .join("Programs")
            .join("Horizon")
            .join("horizon-launcher.exe")
    } else {
        let home = std::env::var("HOME").unwrap_or_default();
        PathBuf::from(home)
            .join(".local")
            .join("bin")
            .join("horizon-launcher")
    }
}

fn read_tui_version() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .map(|d| d.join(TUI_VERSION_FILE))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "0.0.0".into())
}

fn write_tui_version(v: &str) {
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .map(|d| d.join(TUI_VERSION_FILE))
    {
        let _ = std::fs::write(p, v);
    }
}

fn fetch_latest_tui_version() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", TUI_REPO);
    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read {}", e))?;
    // crude JSON extraction – look for "tag_name":"vX.Y.Z"
    if let Some(i) = body.find("\"tag_name\"") {
        let rest = &body[i..];
        if let Some(c) = rest.find(':') {
            let after = &rest[c + 1..];
            if let Some(q1) = after.find('"') {
                let inner = &after[q1 + 1..];
                if let Some(q2) = inner.find('"') {
                    return Ok(inner[..q2].trim_start_matches('v').to_string());
                }
            }
        }
    }
    Err("no tag_name".into())
}

fn download_tui<F>(version: &str, mut on_pct: F) -> Result<(), String>
where
    F: FnMut(f64, String),
{
    let url = format!(
        "https://github.com/{}/releases/download/v{}/Horizon-tui-{}.zip",
        TUI_REPO, version, version
    );
    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let tmp = std::env::temp_dir().join(format!("horizon-tui-{}.zip", version));
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("create: {}", e))?;
    let mut buf = [0u8; 16 * 1024];
    let mut done = 0u64;
    let mut last = -1.0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("read: {}", e))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| format!("write: {}", e))?;
        done += n as u64;
        if total > 0 {
            let pct = (done as f64 / total as f64) * 100.0;
            if pct - last >= 1.0 {
                last = pct;
                on_pct(
                    pct,
                    format!("Downloading {:.0}% ({}/{} KB)", pct, done / 1024, total / 1024),
                );
            }
        }
    }
    // extract – assume `unzip` exists
    let dest = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .ok_or("no exe dir")?;
    let _ = Command::new("unzip")
        .arg("-o")
        .arg(&tmp)
        .arg("-d")
        .arg(&dest)
        .status();
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

fn search_for_launcher() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let candidates = [
        format!("{}/.local/bin/horizon-launcher", home),
        format!("{}/Documents/HorizonMC/horizon-launcher", home),
        "/usr/local/bin/horizon-launcher".into(),
        "/usr/bin/horizon-launcher".into(),
    ];
    for c in &candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            paths.push(p);
        }
    }
    // Also search $PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            let p = PathBuf::from(dir).join("horizon-launcher");
            if p.is_file() && !paths.contains(&p) {
                paths.push(p);
            }
        }
    }
    paths
}