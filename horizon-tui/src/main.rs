// src/main.rs
mod login;
mod mainmenu;
mod modpage;
mod installmod;
mod modpage_dex;
mod tui;

use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind,
        MouseEventKind,
    },
    execute,
};
use ratatui::{style::Color, DefaultTerminal};
use std::fs;
use std::io::{stdout, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tui::{BootPhase, BootState};

const TUI_REPO: &str = "xrejenx/HorizonTUI-Unofficial";
const LAUNCHER_REPO: &str = "horizon-rust/horizon";
const TUI_VERSION_FILE: &str = ".version.txt";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

// ─────────────────────────────────────────────────────────────
// Theme Configuration (Classic BIOS Palette)
// ─────────────────────────────────────────────────────────────
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub muted: Color,
    pub border: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Color::Black,                // Standard terminal black
            fg: Color::White,
            accent: Color::Cyan,             // BIOS Highlight block
            accent_text: Color::Black,       // Text inside highlight
            muted: Color::Gray,
            border: Color::Cyan,             // Classic Cyan borders
        }
    }
}

// ─────────────────────────────────────────────────────────────
// App State
// ─────────────────────────────────────────────────────────────
#[derive(PartialEq, Clone, Copy)]
pub enum AppScreen {
    Login,
    MainMenu,
    ModPage,
    ModPageDex,
}

pub struct App {
    pub screen: AppScreen,
    pub launcher_path: Option<PathBuf>,
    pub login_state: login::LoginState,
    pub menu_state: mainmenu::MainMenuState,
    pub mod_page_state: modpage::ModPageState,
    pub install_state: installmod::InstallState,
    pub dex_state: modpage_dex::DexState,
    pub base_dir: PathBuf,
    pub zip_dir: PathBuf,
    pub log_dir: PathBuf,
    pub session_log: Option<fs::File>,
    pub should_quit: bool,
    pub theme: Theme,
}

impl App {
    pub fn quit(&mut self) {
        self.should_quit = true;
    }
}

// ─────────────────────────────────────────────────────────────
// Entry
// ─────────────────────────────────────────────────────────────
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = ratatui::init();
    let _ = execute!(stdout(), EnableMouseCapture);

    let res = (|| -> Result<(), Box<dyn std::error::Error>> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        
        let base_dir = exe_dir.join("xREJENx").join("TUI");
        let zip_dir = base_dir.join("ZIP");
        let log_dir = base_dir.join("LOG");
        
        let _ = fs::create_dir_all(&zip_dir);
        let _ = fs::create_dir_all(&log_dir);

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let date_str = Command::new("date")
            .arg("+%d-%m-%y_%H-%M-%S")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| format!("{}", now));
        
        let log_path = log_dir.join(format!("{}.txt", date_str));
        let session_log = fs::File::create(&log_path).ok();

        let mut app = App {
            screen: AppScreen::Login,
            launcher_path: None,
            login_state: login::LoginState::default(),
            menu_state: mainmenu::MainMenuState::default(),
            mod_page_state: modpage::ModPageState::default(),
            install_state: installmod::InstallState::default(),
            dex_state: modpage_dex::DexState::default(),
            base_dir,
            zip_dir,
            log_dir,
            session_log,
            should_quit: false,
            theme: Theme::default(),
        };

        run_boot(&mut terminal, &mut app)?;

        if app.launcher_path.is_some() {
            app.screen = AppScreen::Login;
            run_main_loop(&mut terminal, &mut app)?;
        }
        Ok(())
    })();

    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    let _ = execute!(stdout(), crossterm::terminal::Clear(crossterm::terminal::ClearType::All));
    let _ = execute!(stdout(), crossterm::cursor::MoveTo(0, 0));
    
    res
}

// ─────────────────────────────────────────────────────────────
// Boot flow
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
        Ok(_) => {}
        Err(DepError::NoPkgMgr) => {
            boot.input_mode = true;
            boot.status = "No package manager found. Enter command to install curl git unzip jq:".into();
            loop {
                terminal.draw(|f| tui::draw(f, &boot))?;
                if !event::poll(Duration::from_millis(100))? { continue; }
                if let Event::Key(k) = event::read()? {
                    if k.kind != KeyEventKind::Press { continue; }
                    match k.code {
                        KeyCode::Esc => return Err("cancelled".into()),
                        KeyCode::Char(c) => boot.input_buffer.push(c),
                        KeyCode::Backspace => { boot.input_buffer.pop(); },
                        KeyCode::Enter if !boot.input_buffer.is_empty() => {
                            let cmd = boot.input_buffer.clone();
                            boot.input_mode = false;
                            let _ = Command::new("sh").arg("-c").arg(&cmd).status();
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        Err(DepError::Failed(msg)) => {
            boot.status = format!("Failed: {}", msg);
            terminal.draw(|f| tui::draw(f, &boot))?;
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    // ── Phase 2: TUI update ────────────────────────────────
    boot.phase = BootPhase::TuiUpdate;
    boot.progress = 0.0;
    boot.input_mode = false;
    boot.status = "Checking TUI update...".into();
    terminal.draw(|f| tui::draw(f, &boot))?;
    let _ = tui_update(&mut boot, terminal);

    // ── Phase 3: Launcher Download ─────────────────────────
    boot.phase = BootPhase::LauncherUpdate;
    boot.progress = 0.0;
    boot.status = "Checking Launcher...".into();
    terminal.draw(|f| tui::draw(f, &boot))?;
    let _ = download_launcher(&mut boot, terminal, app);

    // ── Phase 4: Locate launcher ───────────────────────────
    boot.phase = BootPhase::LauncherLocate;
    boot.progress = 100.0;
    boot.found_paths = search_launchers(app.base_dir.clone());

    if boot.found_paths.len() == 1 {
        app.launcher_path = Some(boot.found_paths[0].clone());
        boot.status = format!("Using {}", boot.found_paths[0].display());
        terminal.draw(|f| tui::draw(f, &boot))?;
        std::thread::sleep(Duration::from_millis(600));
        return Ok(());
    }

    if boot.found_paths.is_empty() {
        boot.input_mode = true;
        boot.status = "No launcher found. Enter path:".into();
    } else {
        boot.status = format!("Found {} launchers — select one", boot.found_paths.len());
    }

    while app.launcher_path.is_none() {
        terminal.draw(|f| tui::draw(f, &boot))?;
        if !event::poll(Duration::from_millis(100))? { continue; }
        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Esc => return Err("cancelled".into()),
                KeyCode::Up => {
                    if !boot.input_mode && boot.selected_path > 0 { boot.selected_path -= 1; }
                }
                KeyCode::Down => {
                    if !boot.input_mode && boot.selected_path + 1 < boot.found_paths.len() { boot.selected_path += 1; }
                }
                KeyCode::Char(c) => { if boot.input_mode { boot.input_buffer.push(c); } }
                KeyCode::Backspace => { if boot.input_mode { boot.input_buffer.pop(); } }
                KeyCode::Enter => {
                    if boot.input_mode {
                        if !boot.input_buffer.is_empty() {
                            let p = PathBuf::from(&boot.input_buffer);
                            if p.is_file() { app.launcher_path = Some(p); }
                        }
                    } else if !boot.found_paths.is_empty() {
                        app.launcher_path = Some(boot.found_paths[boot.selected_path].clone());
                    }
                }
                _ => {}
            },
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => {
                    if !boot.input_mode && boot.selected_path + 1 < boot.found_paths.len() { boot.selected_path += 1; }
                }
                MouseEventKind::ScrollUp => {
                    if !boot.input_mode && boot.selected_path > 0 { boot.selected_path -= 1; }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────
// Dependency Installer
// ─────────────────────────────────────────────────────────────
enum DepError { NoPkgMgr, Failed(String) }

fn install_deps(boot: &mut BootState, terminal: &mut DefaultTerminal) -> Result<bool, DepError> {
    if !cfg!(target_os = "linux") { return Ok(true); }
    let has = |name: &str| Command::new("which").arg(name).output().map(|o| o.status.success()).unwrap_or(false);

    if has("curl") && has("jq") && has("git") && has("unzip") && has("tar") {
        boot.progress = 100.0;
        boot.status = "Dependencies OK".into();
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(true);
    }

    let pkg_cmd = if has("apt-get") { Some("apt-get install -y") }
        else if has("dnf") { Some("dnf install -y") }
        else if has("pacman") { Some("pacman -S --noconfirm --needed") }
        else if has("zypper") { Some("zypper install -y") }
        else if has("apk") { Some("apk add") }
        else if has("xbps-install") { Some("xbps-install -y") }
        else { None };

    let Some(cmd) = pkg_cmd else { return Err(DepError::NoPkgMgr); };

    boot.status = format!("Installing via: {}", cmd);
    boot.progress = 50.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    let status = Command::new("sh").arg("-c").arg(format!("{} curl git unzip jq tar", cmd)).status().map_err(|e| DepError::Failed(e.to_string()))?;

    if !status.success() { return Err(DepError::Failed("Installer failed".into())); }
    boot.progress = 100.0;
    boot.status = "Dependencies installed".into();
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(false)
}

// ─────────────────────────────────────────────────────────────
// TUI Self-Update
// ─────────────────────────────────────────────────────────────
fn tui_update(boot: &mut BootState, terminal: &mut DefaultTerminal) -> Result<(), String> {
    let local = read_tui_version();
    let remote = fetch_latest_version().unwrap_or_else(|_| local.clone());

    if remote == local {
        boot.status = format!("TUI is up-to-date ({})", local);
        boot.progress = 100.0;
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(());
    }

    boot.status = format!("Updating TUI {} → {}...", local, remote);
    boot.progress = 0.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    download_tui(&remote, |pct, msg, bytes| {
        boot.progress = pct;
        boot.status = msg;
        boot.bytes = bytes;
        let _ = terminal.draw(|f| tui::draw(f, boot));
    })?;

    write_tui_version(&remote);
    boot.progress = 100.0;
    boot.status = format!("TUI updated to {}", remote);
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(())
}

// ─────────────────────────────────────────────────────────────
// Launcher Download (GitHub API)
// ─────────────────────────────────────────────────────────────
fn download_launcher(boot: &mut BootState, terminal: &mut DefaultTerminal, app: &App) -> Result<(), String> {
    let exe_path = app.base_dir.join("horizon-launcher");
    if exe_path.is_file() {
        boot.status = "Launcher found".into();
        boot.progress = 100.0;
        terminal.draw(|f| tui::draw(f, boot)).ok();
        return Ok(());
    }

    boot.status = "Fetching launcher release info…".into();
    boot.progress = 0.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    let api_url = format!("https://api.github.com/repos/{}/releases", LAUNCHER_REPO);
    let resp = ureq::get(&api_url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("API error: {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read error: {}", e))?;

    let release = extract_launcher_release(&body).ok_or("No launcher release found")?;
    let asset_url = extract_linux_asset(&release).ok_or("No Linux asset found in release")?;

    boot.status = format!("Downloading: {:.0}%", 0);
    boot.progress = 0.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    let resp = ureq::get(&asset_url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Download error: {}", e))?;

    let total: u64 = resp.header("Content-Length").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut reader = resp.into_reader();
    let tmp_path = app.zip_dir.join("launcher_download.tar.gz");
    let mut f = fs::File::create(&tmp_path).map_err(|e| format!("Create file error: {}", e))?;

    let mut buf = [0u8; 16 * 1024];
    let mut done = 0u64;
    let mut last = -1.0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Read error: {}", e))?;
        if n == 0 { break; }
        f.write_all(&buf[..n]).map_err(|e| format!("Write error: {}", e))?;
        done += n as u64;

        if total > 0 {
            let pct = (done as f64 / total as f64) * 100.0;
            if pct - last >= 1.0 {
                last = pct;
                boot.progress = pct;
                boot.bytes = Some((done, total));
                boot.status = format!("Downloading: {:.0}%", pct);
                let _ = terminal.draw(|f| tui::draw(f, boot));
            }
        }
    }
    drop(f);

    boot.status = "Extracting…".into();
    boot.progress = 100.0;
    terminal.draw(|f| tui::draw(f, boot)).ok();

    let dest = app.base_dir.clone();
    if tmp_path.extension().and_then(|s| s.to_str()) == Some("gz") {
        let _ = Command::new("tar")
            .arg("-xf")
            .arg(&tmp_path)
            .arg("-C")
            .arg(&dest)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    } else {
        let _ = fs::rename(&tmp_path, &exe_path);
    }

    if let Ok(entries) = fs::read_dir(&dest) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && p.file_name().unwrap().to_string_lossy().contains("horizon-launcher") && p != exe_path {
                let _ = fs::rename(p, &exe_path);
                break;
            }
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&exe_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&exe_path, perms);
        }
    }

    boot.status = "Launcher ready".into();
    terminal.draw(|f| tui::draw(f, boot)).ok();
    Ok(())
}

fn extract_launcher_release(json: &str) -> Option<String> {
    let mut start = 0;
    while let Some(pos) = json[start..].find("\"tag_name\"") {
        let abs_pos = start + pos;
        let rest = &json[abs_pos..];
        if let Some(colon) = rest.find(':') {
            let after_colon = &rest[colon + 1..];
            if let Some(start_quote) = after_colon.find('"') {
                let inner = &after_colon[start_quote + 1..];
                if let Some(end_quote) = inner.find('"') {
                    let tag = &inner[..end_quote];
                    if tag.starts_with("launcher-v") || tag.starts_with("launcher@") {
                        return Some(rest.to_string());
                    }
                }
            }
        }
        start = abs_pos + 1;
    }
    None
}

fn extract_linux_asset(release_json: &str) -> Option<String> {
    let patterns = [
        "horizon-launcher-linux-x86_64.tar.gz",
        "horizon-launcher-linux-x86_64.AppImage",
        "horizon-linux-x86_64.tar.gz",
    ];
    for pattern in patterns {
        if let Some(pos) = release_json.find(pattern) {
            let before = &release_json[..pos];
            if let Some(url_start) = before.rfind("https://") {
                let url_end = release_json[pos..].find('"').unwrap_or(pos);
                let url = &release_json[url_start..pos + url_end];
                if url.ends_with(pattern) {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

// ─────────────────────────────────────────────────────────────
// Login Loop & Helpers
// ─────────────────────────────────────────────────────────────
fn run_main_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(p) = app.launcher_path.clone() {
        app.login_state.refresh(&p, &app.log_dir, &mut app.session_log);
    }

    while !app.should_quit {
        if app.login_state.poll_sign_in() {
            if let Some(p) = app.launcher_path.clone() {
                app.login_state.finish_sign_in(&p, &app.log_dir, &mut app.session_log);
            }
        }

        app.menu_state.poll_refresh();

        terminal.draw(|f| match app.screen {
            AppScreen::Login => login::draw(f, app),
            AppScreen::MainMenu => {
                mainmenu::draw(f, app);
                if app.mod_page_state.show {
                    modpage::draw(f, app);
                }
                if app.install_state.open {
                    installmod::draw(f, app);
                }
                if app.dex_state.open {
                    modpage_dex::draw(f, app);
                }
            },
            AppScreen::ModPage => {
                modpage::draw(f, app);
                if app.install_state.open {
                    installmod::draw(f, app);
                }
                if app.dex_state.open {
                    modpage_dex::draw(f, app);
                }
            },
            AppScreen::ModPageDex => modpage_dex::draw(f, app),
        })?;

        if !event::poll(Duration::from_millis(100))? { continue; }

        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                match app.screen {
                    AppScreen::Login => {
                        if app.login_state.is_signing_in() {
                            if matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) { return Ok(()); }
                            continue;
                        }
                        let launcher = match app.launcher_path.clone() {
                            Some(p) => p,
                            None => return Ok(()),
                        };
                        let log_dir = app.log_dir.clone();
                        match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                            KeyCode::Tab => app.login_state.toggle_focus(),
                            KeyCode::Down | KeyCode::Char('j') => app.login_state.move_down(),
                            KeyCode::Up | KeyCode::Char('k') => app.login_state.move_up(),
                            KeyCode::Right | KeyCode::Char('l') => app.login_state.move_right(),
                            KeyCode::Left | KeyCode::Char('h') => app.login_state.move_left(),
                            KeyCode::Enter => {
                                if app.login_state.focus == login::LoginFocus::Accounts {
                                    if app.login_state.accounts.is_empty() {
                                        let _ = app.login_state.start_sign_in(&launcher, &log_dir, &mut app.session_log);
                                    } else {
                                        let name = app.login_state.accounts[app.login_state.selected].name.clone();
                                        if let Err(e) = app.login_state.select_account(&launcher, &name, &log_dir, &mut app.session_log) {
                                            app.login_state.status = format!("Failed: {}", e);
                                        } else {
                                            app.login_state.status = format!("Switched to {}", name);
                                        }
                                    }
                                } else {
                                    match app.login_state.btn_selected {
                                        0 => { let _ = app.login_state.start_sign_in(&launcher, &log_dir, &mut app.session_log); }
                                        1 => { let _ = app.login_state.start_sign_in(&launcher, &log_dir, &mut app.session_log); }
                                        2 => { 
                                            if app.login_state.is_logged_in() { 
                                                app.screen = AppScreen::MainMenu; 
                                                if let Some(p) = app.launcher_path.clone() {
                                                    app.menu_state.start_refresh(&p, &app.base_dir);
                                                }
                                            } else {
                                                app.login_state.status = "Must be logged in to continue".into();
                                            }
                                        }
                                        3 => return Ok(()),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    AppScreen::MainMenu => {
                        if app.dex_state.open {
                            modpage_dex::handle_key(app, k.code);
                        } else if app.install_state.open {
                            installmod::handle_key(app, k.code);
                        } else if app.mod_page_state.show {
                            modpage::handle_key(app, k.code);
                        } else {
                            mainmenu::handle_key(app, k.code);
                        }
                    }
                    AppScreen::ModPage => {
                        if app.install_state.open {
                            installmod::handle_key(app, k.code);
                        } else {
                            modpage::handle_key(app, k.code);
                        }
                    }
                    AppScreen::ModPageDex => {
                        modpage_dex::handle_key(app, k.code);
                    }
                }
            }
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => {
                    if app.screen == AppScreen::Login { app.login_state.move_down(); }
                    else { mainmenu::handle_scroll(app, 1); }
                }
                MouseEventKind::ScrollUp => {
                    if app.screen == AppScreen::Login { app.login_state.move_up(); }
                    else { mainmenu::handle_scroll(app, -1); }
                }
                MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                    let launcher = app.launcher_path.clone().unwrap_or_default();
                    if app.screen == AppScreen::Login {
                        app.login_state.handle_click(m.column, m.row, &launcher, &app.log_dir);
                    } else if app.screen == AppScreen::MainMenu {
                        if app.dex_state.open {
                            // handle click in dex if needed
                        } else if app.install_state.open {
                            // handle click in install if needed
                        } else if app.mod_page_state.show {
                            modpage::handle_click(app, m.column, m.row);
                        } else {
                            mainmenu::handle_click(app, m.column, m.row);
                        }
                    } else if app.screen == AppScreen::ModPage {
                        modpage::handle_click(app, m.column, m.row);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(())
}

fn search_launchers(base: PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>, seen: &mut std::collections::HashSet<PathBuf>| {
        if p.is_file() && seen.insert(p.clone()) { out.push(p); }
    };

    let home = std::env::var("HOME").unwrap_or_default();
    
    push(base.join("horizon-launcher"), &mut out, &mut seen);

    let cfg = PathBuf::from(&home).join(".config/horizon-cli/path.conf");
    if let Ok(s) = std::fs::read_to_string(&cfg) {
        let dir = s.trim();
        if !dir.is_empty() { push(PathBuf::from(dir).join("horizon-launcher"), &mut out, &mut seen); }
    }

    for c in [format!("{}/.local/bin/horizon-launcher", home), format!("{}/Documents/HorizonMC/horizon-launcher", home)] {
        push(PathBuf::from(c), &mut out, &mut seen);
    }
    out
}

fn read_tui_version() -> String {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .map(|d| d.join(TUI_VERSION_FILE)).and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string()).unwrap_or_else(|| "0.0.0".into())
}

fn write_tui_version(v: &str) {
    if let Some(p) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).map(|d| d.join(TUI_VERSION_FILE)) {
        let _ = std::fs::write(p, v);
    }
}

fn fetch_latest_version() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", TUI_REPO);
    let resp = ureq::get(&url).set("User-Agent", USER_AGENT).call().map_err(|e| format!("HTTP {}", e))?;
    let body = resp.into_string().map_err(|e| format!("Read {}", e))?;
    extract_tag(&body).ok_or_else(|| "no tag_name".into())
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
where F: FnMut(f64, String, Option<(u64, u64)>),
{
    let url = format!("https://github.com/{}/releases/download/v{}/Horizon-tui-{}.zip", TUI_REPO, version, version);
    let resp = ureq::get(&url).set("User-Agent", USER_AGENT).call().map_err(|e| format!("HTTP {}", e))?;
    let total: u64 = resp.header("Content-Length").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut reader = resp.into_reader();
    let tmp = std::env::temp_dir().join(format!("horizon-tui-{}.zip", version));
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("create: {}", e))?;
    let mut buf = [0u8; 16 * 1024];
    let mut done = 0u64;
    let mut last = -1.0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("read: {}", e))?;
        if n == 0 { break; }
        f.write_all(&buf[..n]).map_err(|e| format!("write: {}", e))?;
        done += n as u64;
        if total > 0 {
            let pct = (done as f64 / total as f64) * 100.0;
            if pct - last >= 1.0 {
                last = pct;
                on_pct(pct, format!("Downloading {:.0}%", pct), Some((done, total)));
            }
        }
    }
    let dest = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).ok_or("no exe dir")?;
    let _ = Command::new("unzip").arg("-o").arg(&tmp).arg("-d").arg(&dest).status();
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}