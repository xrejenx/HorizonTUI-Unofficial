// src/login.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};
use serde::Deserialize;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use crate::App;

#[derive(Deserialize, Clone)]
pub struct Account {
    pub name: String,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub authentication: Option<Auth>,
}

#[derive(Deserialize, Clone)]
pub struct Auth {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Deserialize)]
struct AccountListResponse {
    #[serde(default)]
    accounts: Vec<Account>,
}

pub enum SignInEvent {
    Line(String),
    Exited(bool),
}

pub enum SignInState {
    Idle,
    Running {
        rx: Receiver<SignInEvent>,
        _waiter: thread::JoinHandle<()>,
        output: String,
        finished: Option<bool>,
    },
}

pub struct LoginState {
    pub accounts: Vec<Account>,
    pub selected: usize, // Unified index across accounts and buttons
    pub status: String,
    pub sign_in: SignInState,
    pub url_rect: Option<Rect>,
    pub buttons: Vec<&'static str>,
    pub device_code: Option<String>,
    pub verification_url: Option<String>,
}

impl Default for LoginState {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            selected: 0,
            status: String::new(),
            sign_in: SignInState::Idle,
            url_rect: None,
            buttons: vec!["Login", "Switch", "Continue", "Quit"],
            device_code: None,
            verification_url: None,
        }
    }
}

impl LoginState {
    pub fn active(&self) -> Option<&Account> {
        self.accounts.iter().find(|a| a.selected)
    }

    pub fn is_logged_in(&self) -> bool {
        self.active().is_some()
    }

    pub fn is_signing_in(&self) -> bool {
        matches!(self.sign_in, SignInState::Running { .. })
    }

    // Unified item count
    fn total_items(&self) -> usize {
        self.accounts.len() + self.buttons.len()
    }

    // Is the selected index pointing at an account?
    fn is_account_selected(&self) -> bool {
        self.selected < self.accounts.len()
    }

    // Index of the selected button (if a button is selected)
    fn button_index(&self) -> usize {
        self.selected.saturating_sub(self.accounts.len())
    }

    // Move up through all items
    pub fn move_up(&mut self) {
        let total = self.total_items();
        if total == 0 { return; }
        self.selected = (self.selected + total - 1) % total;
    }

    // Move down through all items
    pub fn move_down(&mut self) {
        let total = self.total_items();
        if total == 0 { return; }
        self.selected = (self.selected + 1) % total;
    }

    // Trigger the selected item (account or button)
    pub fn trigger_selected(&mut self, launcher: &Path, log_dir: &Path, session_log: &mut Option<fs::File>) {
        if self.is_account_selected() {
            // Select account (same as pressing Enter on an account)
            if self.accounts.is_empty() {
                let _ = self.start_sign_in(launcher, log_dir, session_log);
            } else {
                let name = self.accounts[self.selected].name.clone();
                if let Err(e) = self.select_account(launcher, &name, log_dir, session_log) {
                    self.status = format!("Failed: {}", e);
                } else {
                    self.status = format!("Switched to {}", name);
                }
            }
        } else {
            // Button action
            let idx = self.button_index();
            if idx < self.buttons.len() {
                match self.buttons[idx] {
                    "Login" | "Switch" => {
                        let _ = self.start_sign_in(launcher, log_dir, session_log);
                    }
                    "Continue" => {
                        if self.is_logged_in() { self.status = "Proceeding to main menu…".into(); }
                    }
                    "Quit" => {
                        std::process::exit(0);
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn handle_click(&mut self, x: u16, y: u16, _launcher: &Path, _log_dir: &Path) {
        if let Some(rect) = self.url_rect {
            if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
                if let Some(url) = &self.verification_url {
                    #[cfg(target_os = "linux")]
                    let _ = Command::new("xdg-open").arg(url).spawn();
                    #[cfg(target_os = "macos")]
                    let _ = Command::new("open").arg(url).spawn();
                    #[cfg(target_os = "windows")]
                    let _ = Command::new("cmd").args(["/C", "start", url]).spawn();
                }
                return;
            }
        }
    }

    pub fn refresh(&mut self, launcher: &Path, _log_dir: &Path, session_log: &mut Option<fs::File>) {
        let out = Command::new(launcher).args(["account", "list", "--json"]).output();
        if let Ok(o) = &out {
            if let Some(log) = session_log.as_mut() {
                let _ = writeln!(log, "=== CMD: account list ===");
                let _ = writeln!(log, "STATUS: {:?}", o.status);
                let _ = writeln!(log, "--- STDOUT ---");
                let _ = log.write_all(&o.stdout);
                let _ = writeln!(log, "\n--- STDERR ---");
                let _ = log.write_all(&o.stderr);
            }
            let txt = String::from_utf8_lossy(&o.stdout).to_string();
            let stripped = strip_json_prefix(&txt);
            match serde_json::from_str::<AccountListResponse>(stripped) {
                Ok(resp) => {
                    self.accounts = resp.accounts;
                    // Adjust selected index if it's out of bounds
                    let total = self.total_items();
                    if self.selected >= total { self.selected = 0; }
                    self.status = if self.accounts.is_empty() {
                        "No accounts — press Login".into()
                    } else {
                        format!("{} account(s)", self.accounts.len())
                    };
                }
                Err(e) => {
                    self.status = format!("JSON parse failed: {}", e);
                    self.accounts.clear();
                }
            }
        } else if let Err(e) = out {
            self.status = format!("Failed to run launcher: {}", e);
            self.accounts.clear();
        }
    }

    pub fn start_sign_in(&mut self, launcher: &Path, _log_dir: &Path, session_log: &mut Option<fs::File>) -> Result<(), String> {
        if self.is_signing_in() { return Ok(()); }
        let mut child: Child = Command::new(launcher)
            .args(["account", "sign-in"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn: {}", e))?;

        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = mpsc::channel::<SignInEvent>();

        // Try to clone the file to pass into the threads
        let log_out = session_log.as_ref().and_then(|f| f.try_clone().ok())
            .map(|f| std::sync::Arc::new(std::sync::Mutex::new(f)));
        let log_err = log_out.clone();

        let tx_out = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().flatten() {
                if let Some(log) = &log_out {
                    if let Ok(mut f) = log.lock() {
                        let _ = writeln!(f, "{}", line);
                    }
                }
                let _ = tx_out.send(SignInEvent::Line(line));
            }
        });

        let tx_err = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().flatten() {
                if let Some(log) = &log_err {
                    if let Ok(mut f) = log.lock() {
                        let _ = writeln!(f, "[ERR] {}", line);
                    }
                }
                let _ = tx_err.send(SignInEvent::Line(line));
            }
        });

        let tx_wait = tx.clone();
        let waiter = thread::spawn(move || {
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            let _ = tx_wait.send(SignInEvent::Exited(ok));
        });

        self.sign_in = SignInState::Running {
            rx, _waiter: waiter, output: String::new(), finished: None,
        };
        self.status = "Signing in…".into();
        Ok(())
    }

    pub fn poll_sign_in(&mut self) -> bool {
        let mut finished = false;
        if let SignInState::Running { rx, output, finished: fin, .. } = &mut self.sign_in {
            while let Ok(evt) = rx.try_recv() {
                match evt {
                    SignInEvent::Line(s) => {
                        output.push_str(&s);
                        output.push('\n');
                        if let Some(code) = extract_device_code(&s) {
                            self.device_code = Some(code);
                        }
                        if let Some(url) = extract_verification_url(&s) {
                            self.verification_url = Some(url);
                        }
                    }
                    SignInEvent::Exited(ok) => {
                        *fin = Some(ok);
                        finished = true;
                    }
                }
            }
        }
        finished
    }

    pub fn finish_sign_in(&mut self, launcher: &Path, log_dir: &Path, session_log: &mut Option<fs::File>) {
        self.sign_in = SignInState::Idle;
        self.refresh(launcher, log_dir, session_log);
    }

    pub fn select_account(&mut self, launcher: &Path, name: &str, log_dir: &Path, session_log: &mut Option<fs::File>) -> Result<(), String> {
        let out = Command::new(launcher).args(["account", "select", name]).output().map_err(|e| e.to_string())?;
        
        if let Some(log) = session_log.as_mut() {
            let _ = writeln!(log, "=== CMD: account select {} ===", name);
            let _ = writeln!(log, "STATUS: {:?}", out.status);
            let _ = writeln!(log, "--- STDOUT ---");
            let _ = log.write_all(&out.stdout);
            let _ = writeln!(log, "\n--- STDERR ---");
            let _ = log.write_all(&out.stderr);
        }

        if out.status.success() {
            self.refresh(launcher, log_dir, session_log);
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

fn extract_device_code(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    if let Some(pos) = lower.find("code") {
        let rest = &line[pos + 4..];
        let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
        let potential_code: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        if potential_code.len() >= 4 {
            return Some(potential_code);
        }
    }
    None
}

fn extract_verification_url(line: &str) -> Option<String> {
    for word in line.split_whitespace() {
        if word.starts_with("https://") {
            let cleaned = word
                .trim_matches(|c: char| !c.is_ascii_graphic())
                .trim_end_matches(|c: char| matches!(c, ',' | '.' | ')' | ']'));
            return Some(cleaned.to_string());
        }
    }
    None
}

fn strip_json_prefix(s: &str) -> &str {
    match s.find(['{', '[']) {
        Some(i) => &s[i..],
        None => s,
    }
}

// ─────────────────────────────────────────────────────────────
// Draw
// ─────────────────────────────────────────────────────────────
pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let popup = centered_rect(60, 28, area);
    f.render_widget(Clear, popup);

    let block = Block::default().borders(Borders::ALL).title(" Login ");
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let login = &mut app.login_state;

    if login.is_signing_in() {
        draw_signing_in(f, inner, login);
        return;
    }

    let chunks = Layout::vertical([
        Constraint::Length(1), // spacer
        Constraint::Length(1), // status line
        Constraint::Length(1), // spacer
        Constraint::Min(5),    // accounts list
        Constraint::Length(1), // spacer
        Constraint::Length(3), // buttons
        Constraint::Length(1), // status msg
    ])
    .split(inner);

    let (status, color) = if let Some(active) = login.active() {
        (format!("Login as \"{}\"", active.name), Color::Green)
    } else {
        ("Not logged in".to_string(), Color::Red)
    };
    f.render_widget(
        Paragraph::new(status).alignment(Alignment::Center)
            .style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
        chunks[1],
    );

    // Render accounts list
    if login.accounts.is_empty() {
        f.render_widget(
            Paragraph::new("No accounts yet.").alignment(Alignment::Center)
                .style(Style::default().fg(Color::DarkGray)),
            chunks[3],
        );
    } else {
        let items: Vec<ListItem> = login.accounts.iter().enumerate().map(|(i, a)| {
            let star = if a.selected { "*" } else { " " };
            let state = a.authentication.as_ref().map(|x| x.state.as_str()).unwrap_or("unknown");
            let text = format!(" {} {} ({})", star, a.name, state);
            let style = if i == login.selected {
                Style::default().fg(Color::Black).bg(Color::Green).add_modifier(Modifier::BOLD)
            } else if a.selected {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(text, style)))
        }).collect();

        let list = List::new(items);
        let mut st = ListState::default();
        st.select(Some(login.selected));
        f.render_stateful_widget(list, chunks[3], &mut st);
    }

    // Render buttons
    let btn_layout = Layout::horizontal([
        Constraint::Length(12), Constraint::Length(12), Constraint::Length(12), Constraint::Min(0)
    ]).split(chunks[5]);

    let btn_start = login.accounts.len();
    for (i, &b) in login.buttons.iter().enumerate() {
        if i >= btn_layout.len() { break; }
        let global_idx = btn_start + i;
        let is_selected = global_idx == login.selected;
        let btn_text = if is_selected { format!("[ {} ]", b) } else { format!("  {}  ", b) };
        let style = if is_selected {
            Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Cyan)
        };
        f.render_widget(Paragraph::new(btn_text).alignment(Alignment::Center).style(style), btn_layout[i]);
    }

    if !login.status.is_empty() {
        f.render_widget(
            Paragraph::new(login.status.clone()).alignment(Alignment::Center)
                .style(Style::default().fg(Color::Yellow)),
            chunks[6],
        );
    }
}

fn draw_signing_in(f: &mut Frame, area: Rect, login: &mut LoginState) {
    let mut text = vec![
        Line::from(""),
        Line::from(Span::styled("Sign-in in progress…", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from(""),
        Line::from(Span::styled("Open this URL in your browser:", Style::default().fg(Color::DarkGray))),
        Line::from(""),
    ];

    if let Some(url) = &login.verification_url {
        text.push(Line::from(Span::styled(url.clone(), Style::default().fg(Color::Cyan).add_modifier(Modifier::UNDERLINED))));
        let url_rect = Rect { x: area.x, y: area.y + 5, width: area.width, height: 1 };
        login.url_rect = Some(url_rect);
    } else {
        text.push(Line::from(Span::styled("(waiting for launcher to print URL…)", Style::default().fg(Color::DarkGray))));
    }

    text.push(Line::from(""));
    text.push(Line::from(Span::styled("Then enter the code:", Style::default().fg(Color::DarkGray))));
    text.push(Line::from(""));

    if let Some(code) = &login.device_code {
        text.push(Line::from(Span::styled(code.clone(), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD))));
    } else {
        text.push(Line::from(Span::styled("(waiting for launcher to print code…)", Style::default().fg(Color::DarkGray))));
    }

    text.push(Line::from(""));
    text.push(Line::from(Span::styled("Complete the sign-in, then wait.", Style::default().fg(Color::DarkGray))));
    text.push(Line::from(""));
    text.push(Line::from(Span::styled("(Click the URL to open it)", Style::default().fg(Color::DarkGray))));

    let p = Paragraph::new(text).alignment(Alignment::Center).wrap(Wrap { trim: true });
    f.render_widget(p, area);
}

fn centered_rect(px: u16, py: u16, r: Rect) -> Rect {
    let v = Layout::vertical([
        Constraint::Percentage((100 - py) / 2),
        Constraint::Percentage(py),
        Constraint::Percentage((100 - py) / 2),
    ]).split(r);
    Layout::horizontal([
        Constraint::Percentage((100 - px) / 2),
        Constraint::Percentage(px),
        Constraint::Percentage((100 - px) / 2),
    ]).split(v[1])[1]
}