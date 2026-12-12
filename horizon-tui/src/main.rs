// src/main.rs
mod login;
mod tui;

use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind,
        MouseEventKind,
    },
    execute,
};
use ratatui::DefaultTerminal;
use std::io::{stdout, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tui::{BootPhase, BootState};

const TUI_REPO: &str = "xrejenx/HorizonTUI-Unofficial";
const TUI_VERSION_FILE: &str = ".version.txt";
const USER_AGENT: &str = "horizon-tui/1.0";

// ─────────────────────────────────────────────────────────────
// App
// ─────────────────────────────────────────────────────────────
#[derive(PartialEq, Clone, Copy)]
pub enum AppScreen {
    Login,
    MainMenu, // future
}

pub struct App {
    pub screen: AppScreen,
    pub launcher_path: Option<PathBuf>,
    pub login_state: login::LoginState,
}

// ─────────────────────────────────────────────────────────────
// Entry
// ─────────────────────────────────────────────────────────────
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = ratatui::init();
    let _ = execute!(stdout(), EnableMouseCapture);

    let mut app = App {
        screen: AppScreen::Login,
        launcher_path: None,
        login_state: login::LoginState::default(),
    };

    let res = run_boot(&mut terminal, &mut app);

    if res.is_ok() && app.launcher_path.is_some() {
        app.screen = AppScreen::Login;
        run_main_loop(&mut terminal, &mut app)?;
    }

    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    res
}

// ─────────────────────────────────────────────────────────────
// Boot flow (all 4 phases)
// ─────────────────────────────────────────────────────────────
fn run_boot(
    terminal: &mut DefaultTerminal,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut boot = BootState::default();

    // ── Phase 1: Dependencies ──────────────────────────────
    boot.phase = BootPhase::InstallDeps;
    boot.status = "Checking dependencies…".into();
    boot.progress = 0.0;
    terminal.draw(|f| tui::draw(f, &boot))?;

    match install_deps(&mut boot, terminal) {
        Ok(true) => {}  // already fine
        Ok(false) => {} // ran installer
        Err(DepError::NoPkgMgr) => {
            boot.input_mode = true;
            boot.status =
                "No package manager found. Enter command to install curl git unzip jq:".into();
            boot.input_buffer.clear();

            loop {
                terminal.draw(|f| tui::draw(f, &boot))?;
                if !event::poll(Duration::from_millis(100))? {
                    continue;
                }
                if let Event::Key(k) = event::read()? {
                    if k.kind != KeyEventKind::Press {
                        continue;
                    }
                    match k.code {
                        KeyCode::Esc => return Err("cancelled".into()),
                        KeyCode::Char(c) => boot.input_buffer.push(c),
                        KeyCode::Backspace => {
                            boot.input_buffer.pop();
                        }
                        KeyCode::Enter if !boot.input_buffer.is_empty() => {
                            let cmd = boot.input_buffer.clone();
                            boot.input_mode = false;
                            boot.status = format!("Running: {}", cmd);
                            terminal.draw(|f| tui::draw(f, &boot))?;
                            let _ = Command::new("sh").arg("-c").arg(&cmd).status();
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        Err(DepError::Failed(msg)) => {
            boot.status = format!("Dependency install failed: {}", msg);
            terminal.draw(|f| tui::draw(f, &boot))?;
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    // ── Phase 2: TUI update ────────────────────────────────
    boot.phase = BootPhase::TuiUpdate;
    boot.progress = 0.0;
    boot.input_mode = false;
    boot.status = "Checking TUI update…".into();
    terminal.draw(|f| tui::draw(f, &boot))?;

    if let Err(e) = tui_update(&mut boot, terminal) {
        boot.status = format!("TUI check failed: {}", e);
        terminal.draw(|f| tui::draw(f, &boot))?;
        std::thread::sleep(Duration::from_millis(1500));
    }

    // ── Phase 3: Launcher update ───────────────────────────
    boot.phase = BootPhase::LauncherUpdate;
    boot.progress = 0.0;
    boot.status = "Checking Launcher update…".into();
    terminal.draw(|f| tui::draw(f, &boot))?;

    if let Err(e) = launcher_update(&mut boot, terminal) {
        boot.status = format!("Launcher check failed: {}", e);
        terminal.draw(|f| tui::draw(f, &boot))?;
        std::thread::sleep(Duration::from_millis(1500));
    }

    // ── Phase 4: Locate launcher ───────────────────────────
    boot.phase = BootPhase::LauncherLocate;
    boot.progress = 100.0;
    boot.found_paths = search_launchers();

    if boot.found_paths.len() == 1 {
        app.launcher_path = Some(boot.found_paths[0].clone());
        boot.status = format!("Using {}", boot.found_paths[0].display());
        terminal.draw(|f| tui::draw(f, &boot))?;
        std::thread::sleep(Duration::from_millis(600));
        return Ok(());
    }

    if boot.found_paths.is_empty() {
        boot.input_mode = true;
        boot.status = "No launcher found. Enter path to horizon-launcher:".into();
    } else {
        boot.status = format!("Found {} launchers — select one", boot.found_paths.len());
    }

    while app.launcher_path.is_none() {
        terminal.draw(|f| tui::draw(f, &boot))?;
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Esc => return Err("cancelled".into()),
                KeyCode::Up => {
                    if !boot.input_mode && boot.selected_path > 0 {
                        boot.selected_path -= 1;
                    }
                }
                KeyCode::Down => {
                    if !boot.input_mode && boot.selected_path + 1 < boot.found_paths.len() {
                        boot.selected_path += 1;
                    }
                }
                KeyCode::Char(c) => {
                    if boot.input_mode {
                        boot.input_buffer.push(c);
                    }
                }
                KeyCode::Backspace => {
                    if boot.input_mode {
                        boot.input_buffer.pop();
                    }
                }
                KeyCode::Enter => {
                    if boot.input_mode {
                        if boot.input_buffer.is_empty() {
                            continue;
                        }
                        let p = PathBuf::from(&boot.input_buffer);
                        if p.is_file() {
                            app.launcher_path = Some(p);
                        } else {
                            boot.status = format!("Not a file: {}", p.display());
                        }
                    } else if !boot.found_paths.is_empty() {
                        app.launcher_path = Some(boot.found_paths[boot.selected_path].clone());
                    }
                }
                _ => {}
            },
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => {
                    if !boot.input_mode && boot.selected_path + 1 < boot.found_paths.len() {
                        boot.selected_path += 1;
                    }
                }
                MouseEventKind::ScrollUp => {
                    if !boot.input_mode && boot.selected_path > 0 {
                        boot.selected_path -= 1;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    Ok(())
}

// ─────────────────────────────────────────────────────────────
// Dependency installer
// ─────────────────────────────────────────────────────────────
enum DepError {
    NoPkgMgr,
    Failed(String),
}

fn install_deps(
    boot: &mut BootState,
    terminal: &mut DefaultTerminal,
) -> Result<bool, DepError> {
    if !cfg!(target_os = "linux") {
        return Ok(true);
    }

    let has = |name: &str| {
        Command::new("which")
            .arg(name)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };

    if has("curl") && has("jq") && has("git") && has("unzip") {
        boot.progress = 100.0;
        boot.status = "Dependencies OK".into();
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(true);
    }

    let pkg_cmd: Option<&str> = if has("apt-get") {
        Some("apt-get install -y")
    } else if has("dnf") {
        Some("dnf install -y")
    } else if has("pacman") {
        Some("pacman -S --noconfirm --needed")
    } else if has("zypper") {
        Some("zypper install -y")
    } else if has("apk") {
        Some("apk add")
    } else if has("xbps-install") {
        Some("xbps-install -y")
    } else if has("emerge") {
        Some("emerge --noreplace")
    } else {
        None
    };

    let Some(cmd) = pkg_cmd else {
        return Err(DepError::NoPkgMgr);
    };

    boot.status = format!("Installing deps via: {}", cmd);
    boot.progress = 50.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    let status = Command::new("sh")
        .arg("-c")
        .arg(format!("{} curl git unzip jq", cmd))
        .status()
        .map_err(|e| DepError::Failed(e.to_string()))?;

    if !status.success() {
        return Err(DepError::Failed(format!(
            "installer exited {}",
            status.code().unwrap_or(-1)
        )));
    }

    boot.progress = 100.0;
    boot.status = "Dependencies installed".into();
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(false)
}

// ─────────────────────────────────────────────────────────────
// TUI self-update
// ─────────────────────────────────────────────────────────────
fn tui_update(
    boot: &mut BootState,
    terminal: &mut DefaultTerminal,
) -> Result<(), String> {
    let local = read_tui_version();
    let remote = fetch_latest_version()?;

    if remote == local {
        boot.progress = 100.0;
        boot.status = format!("TUI is up-to-date ({})", local);
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(());
    }

    boot.progress = 0.0;
    boot.status = format!("Downloading TUI {} → {}…", local, remote);
    terminal.draw(|f| tui::draw(f, boot)).ok();

    download_tui(&remote, |pct, msg| {
        boot.progress = pct;
        boot.status = msg;
        let _ = terminal.draw(|f| tui::draw(f, boot));
    })?;

    write_tui_version(&remote);
    boot.progress = 100.0;
    boot.status = format!("TUI updated to {}", remote);
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(())
}

// ─────────────────────────────────────────────────────────────
// Launcher update (uses launcher's own CLI)
// ─────────────────────────────────────────────────────────────
fn launcher_update(
    boot: &mut BootState,
    terminal: &mut DefaultTerminal,
) -> Result<(), String> {
    let exe = launcher_exe_path();
    if !exe.is_file() {
        boot.status = "Launcher not found yet — skipping update check".into();
        boot.progress = 100.0;
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(());
    }

    let out = Command::new(&exe)
        .args(["update", "--check"])
        .output()
        .map_err(|e| format!("spawn: {}", e))?;

    let txt = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let lower = txt.to_lowercase();

    let up_to_date = lower.contains("up to date")
        || lower.contains("up-to-date")
        || lower.contains("already");

    if up_to_date {
        boot.status = "Launcher is up-to-date".into();
    } else {
        boot.status = "Installing launcher update…".into();
        boot.progress = 50.0;
        terminal.draw(|f| tui::draw(f, boot)).ok();

        let status = Command::new(&exe)
            .args(["update"])
            .status()
            .map_err(|e| format!("update: {}", e))?;

        boot.status = if status.success() {
            "Launcher updated".into()
        } else {
            format!("Launcher update exited ({})", status.code().unwrap_or(-1))
        };
    }

    boot.progress = 100.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(())
}

// ─────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────
fn search_launchers() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let push = |p: PathBuf,
                out: &mut Vec<PathBuf>,
                seen: &mut std::collections::HashSet<PathBuf>| {
        if p.is_file() && seen.insert(p.clone()) {
            out.push(p);
        }
    };

    let home = std::env::var("HOME").unwrap_or_default();

    let cfg = PathBuf::from(&home).join(".config/horizon-cli/path.conf");
    if let Ok(s) = std::fs::read_to_string(&cfg) {
        let dir = s.trim();
        if !dir.is_empty() {
            push(
                PathBuf::from(dir).join("horizon-launcher"),
                &mut out,
                &mut seen,
            );
        }
    }

    for c in [
        format!("{}/.local/bin/horizon-launcher", home),
        format!("{}/Documents/HorizonMC/horizon-launcher", home),
        "/usr/local/bin/horizon-launcher".to_string(),
        "/usr/bin/horizon-launcher".to_string(),
    ] {
        push(PathBuf::from(c), &mut out, &mut seen);
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            push(
                PathBuf::from(dir).join("horizon-launcher"),
                &mut out,
                &mut seen,
            );
        }
    }

    out
}

fn launcher_exe_path() -> PathBuf {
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

fn fetch_latest_version() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", TUI_REPO);
    let resp = ureq::get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read {}", e))?;
    extract_tag(&body).ok_or_else(|| "no tag_name in release".into())
}

fn extract_tag(body: &str) -> Option<String> {
    let i = body.find("\"tag_name\"")?;
    let rest = &body[i..];
    let c = rest.find(':')?;
    let after = &rest[c + 1..];
    let q1 = after.find('"')?;
    let inner = &after[q1 + 1..];
    let q2 = inner.find('"')?;
    Some(inner[..q2].trim_start_matches('v').to_string())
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
                    format!(
                        "Downloading {:.0}% ({}/{} KB)",
                        pct,
                        done / 1024,
                        total / 1024
                    ),
                );
            }
        }
    }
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

// ─────────────────────────────────────────────────────────────
// Login loop
// ─────────────────────────────────────────────────────────────
fn run_main_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    // Initial account refresh
    if let Some(p) = app.launcher_path.clone() {
        app.login_state.refresh(&p);
    }

    loop {
        // 1. Poll sign-in progress
        if app.login_state.poll_sign_in() {
            if let Some(p) = app.launcher_path.clone() {
                app.login_state.finish_sign_in(&p);
            }
        }

        // 2. Draw
        terminal.draw(|f| match app.screen {
            AppScreen::Login => login::draw(f, app),
            AppScreen::MainMenu => {}
        })?;

        // 3. Handle events
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }

        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                // Ignore most keys while signing in
                if app.login_state.is_signing_in() {
                    if matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) {
                        return Ok(());
                    }
                    continue;
                }

                let launcher = match app.launcher_path.clone() {
                    Some(p) => p,
                    None => return Ok(()),
                };

                match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),

                    KeyCode::Down | KeyCode::Char('j') => {
                        if !app.login_state.accounts.is_empty() {
                            app.login_state.selected = (app.login_state.selected + 1)
                                % app.login_state.accounts.len();
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if !app.login_state.accounts.is_empty() {
                            app.login_state.selected = (app.login_state.selected
                                + app.login_state.accounts.len()
                                - 1)
                                % app.login_state.accounts.len();
                        }
                    }

                    KeyCode::Char('l') | KeyCode::Char('L') => {
                        let _ = app.login_state.start_sign_in(&launcher);
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') => {
                        let _ = app.login_state.start_sign_in(&launcher);
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') => {
                        if app.login_state.is_logged_in() {
                            // TODO: transition to AppScreen::MainMenu
                            app.login_state.status = "Proceeding to main menu…".into();
                        }
                    }

                    KeyCode::Enter => {
                        if app.login_state.accounts.is_empty() {
                            let _ = app.login_state.start_sign_in(&launcher);
                        } else {
                            let name = app.login_state.accounts[app.login_state.selected]
                                .name
                                .clone();
                            match app.login_state.select_account(&launcher, &name) {
                                Ok(()) => {
                                    app.login_state.status = format!("Switched to {}", name);
                                }
                                Err(e) => {
                                    app.login_state.status =
                                        format!("Select failed: {}", e);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => {
                    if !app.login_state.accounts.is_empty() {
                        app.login_state.selected = (app.login_state.selected + 1)
                            % app.login_state.accounts.len();
                    }
                }
                MouseEventKind::ScrollUp => {
                    if !app.login_state.accounts.is_empty() {
                        app.login_state.selected = (app.login_state.selected
                            + app.login_state.accounts.len()
                            - 1)
                            % app.login_state.accounts.len();
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}