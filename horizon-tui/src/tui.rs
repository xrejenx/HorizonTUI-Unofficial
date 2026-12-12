// src/tui.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    widgets::{Block, Borders, Clear, Paragraph},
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
// Draw — status text + percentage only (no bar)
// ─────────────────────────────────────────────────────────────
pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup_area = centered_rect(50, 20, area);
    f.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Updating Horizon ");
    let inner_area = block.inner(popup_area);
    f.render_widget(block, popup_area);

    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1), // status
        Constraint::Length(1),
        Constraint::Length(1), // percentage
        Constraint::Min(0),
    ])
    .split(inner_area);

    let status = Paragraph::new(app.boot_status.clone())
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Yellow));
    f.render_widget(status, chunks[1]);

    let percent = Paragraph::new(format!("{:.0}%", app.boot_progress))
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Green));
    f.render_widget(percent, chunks[3]);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let v = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(r);
    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(v[1])[1]
}

// ─────────────────────────────────────────────────────────────
// Update pipeline
//   TUI phase:      0–40%
//   Launcher phase: 40–100%
// ─────────────────────────────────────────────────────────────
pub fn run_updates<F>(app: &mut App, mut redraw: F)
where
    F: FnMut(&App),
{
    // ── Phase 1: TUI ────────────────────────────────────────
    app.boot_progress = 0.0;
    app.boot_status = "Checking TUI update…".to_string();
    redraw(app);

    let local_ver = read_local_tui_version();
    match fetch_latest_tui_version() {
        Ok(remote_ver) => {
            if remote_ver != local_ver {
                app.boot_status = format!("TUI update: {} → {}", local_ver, remote_ver);
                app.boot_progress = 5.0;
                redraw(app);
                std::thread::sleep(std::time::Duration::from_millis(500));

                let result = download_and_install_tui(&remote_ver, |dl_pct, status| {
                    app.boot_progress = 5.0 + dl_pct * 0.35;
                    app.boot_status = status;
                    redraw(app);
                });

                match result {
                    Ok(()) => {
                        write_local_tui_version(&remote_ver);
                        app.boot_status = format!("TUI updated to {}", remote_ver);
                    }
                    Err(e) => {
                        app.boot_status = format!("TUI update failed: {}", e);
                    }
                }
            } else {
                app.boot_status = format!("TUI is up-to-date ({})", local_ver);
            }
        }
        Err(e) => {
            app.boot_status = format!("TUI check skipped: {}", e);
        }
    }
    app.boot_progress = 40.0;
    redraw(app);
    std::thread::sleep(std::time::Duration::from_millis(500));

    // ── Phase 2: Launcher (via `update --check` then `update`) ──
    app.boot_status = "Checking Launcher update…".to_string();
    redraw(app);

    let launcher = launcher_path();
    let check = Command::new(&launcher).args(["update", "--check"]).output();

    match check {
        Ok(out) => {
            let mut combined = String::from_utf8_lossy(&out.stdout).to_string();
            combined.push('\n');
            combined.push_str(&String::from_utf8_lossy(&out.stderr));
            let lower = combined.to_lowercase();

            let no_update = lower.contains("up to date")
                || lower.contains("up-to-date")
                || lower.contains("no update")
                || lower.contains("already")
                || combined.trim().is_empty();

            if no_update {
                app.boot_status = "Launcher is up-to-date".to_string();
            } else if let Some(ver) = parse_launcher_version(&combined) {
                app.boot_status = format!("Launcher update available: {}", ver);
                app.boot_progress = 55.0;
                redraw(app);
                std::thread::sleep(std::time::Duration::from_millis(600));

                app.boot_status = format!("Installing Launcher {}…", ver);
                app.boot_progress = 70.0;
                redraw(app);

                match Command::new(&launcher).args(["update"]).status() {
                    Ok(s) if s.success() => {
                        app.boot_status = format!("Launcher updated to {}", ver);
                    }
                    Ok(s) => {
                        app.boot_status =
                            format!("Launcher update exited ({})", s.code().unwrap_or(-1));
                    }
                    Err(e) => {
                        app.boot_status = format!("Launcher install failed: {}", e);
                    }
                }
            } else {
                app.boot_status = "Launcher update reported (version unknown)".to_string();
            }
        }
        Err(e) => {
            app.boot_status = format!("Launcher check failed: {}", e);
        }
    }

    app.boot_progress = 100.0;
    redraw(app);
    std::thread::sleep(std::time::Duration::from_millis(1000));
}

// ─────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
}

fn read_local_tui_version() -> String {
    exe_dir()
        .map(|d| d.join(TUI_VERSION_FILE))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "0.0.0".to_string())
}

fn write_local_tui_version(ver: &str) {
    if let Some(p) = exe_dir().map(|d| d.join(TUI_VERSION_FILE)) {
        let _ = std::fs::write(p, ver);
    }
}

fn fetch_latest_tui_version() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", TUI_REPO);
    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read {}", e))?;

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
    Err("no tag_name in release".to_string())
}

fn find_zip_asset_url(version: &str) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", TUI_REPO);
    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read {}", e))?;

    let mut fallback: Option<String> = None;
    let mut pos = 0;
    while let Some(i) = body[pos..].find("\"browser_download_url\"") {
        let start = pos + i;
        let rest = &body[start..];
        if let Some(c) = rest.find(':') {
            let after = &rest[c + 1..];
            if let Some(q1) = after.find('"') {
                let inner = &after[q1 + 1..];
                if let Some(q2) = inner.find('"') {
                    let u = &inner[..q2];
                    if u.ends_with(".zip") {
                        if u.contains(version) {
                            return Ok(u.to_string());
                        }
                        if fallback.is_none() {
                            fallback = Some(u.to_string());
                        }
                    }
                }
            }
        }
        pos = start + 1;
    }
    fallback.ok_or_else(|| "no .zip asset in latest release".to_string())
}

fn download_and_install_tui<F>(version: &str, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(f64, String),
{
    let url = find_zip_asset_url(version)?;
    let tmp_zip = std::env::temp_dir().join(format!("horizon-tui-{}.zip", version));

    on_progress(0.0, format!("Downloading TUI {}…", version));

    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;

    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(&tmp_zip).map_err(|e| format!("create: {}", e))?;
    let mut buf = [0u8; 16 * 1024];
    let mut done: u64 = 0;
    let mut last_pct: f64 = -1.0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("read: {}", e))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("write: {}", e))?;
        done += n as u64;
        if total > 0 {
            let pct = (done as f64 / total as f64) * 100.0;
            if pct - last_pct >= 1.0 {
                last_pct = pct;
                on_progress(
                    pct,
                    format!(
                        "Downloading TUI {}… {:.0}% ({}/{} KB)",
                        version,
                        pct,
                        done / 1024,
                        total / 1024
                    ),
                );
            }
        }
    }

    on_progress(95.0, format!("Extracting TUI {}…", version));

    let dest = exe_dir().ok_or("cannot resolve exe dir")?;
    let status = Command::new("unzip")
        .arg("-o")
        .arg(&tmp_zip)
        .arg("-d")
        .arg(&dest)
        .status()
        .map_err(|e| format!("unzip spawn: {}", e))?;
    if !status.success() {
        return Err("unzip failed".to_string());
    }

    let _ = std::fs::remove_file(&tmp_zip);
    on_progress(100.0, format!("TUI updated to {}", version));
    Ok(())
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

fn parse_launcher_version(output: &str) -> Option<String> {
    for word in output.split_whitespace() {
        let cleaned: String = word
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
            .collect();
        if cleaned.len() >= 5
            && cleaned.chars().next().map_or(false, |c| c.is_ascii_digit())
            && cleaned.matches('.').count() >= 1
        {
            return Some(cleaned);
        }
    }
    None
}