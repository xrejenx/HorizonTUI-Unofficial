// src/login.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};
use serde::Deserialize;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use crate::App;

// ─────────────────────────────────────────────────────────────
// Data model
// ─────────────────────────────────────────────────────────────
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

// ─────────────────────────────────────────────────────────────
// Sign-in state machine
// ─────────────────────────────────────────────────────────────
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

// ─────────────────────────────────────────────────────────────
// LoginState
// ─────────────────────────────────────────────────────────────
pub struct LoginState {
    pub accounts: Vec<Account>,
    pub selected: usize,
    pub status: String,
    pub sign_in: SignInState,
}

impl Default for LoginState {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            selected: 0,
            status: String::new(),
            sign_in: SignInState::Idle,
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

    // ── refresh accounts ───────────────────────────────────
    pub fn refresh(&mut self, launcher: &Path) {
        let out = Command::new(launcher)
            .args(["account", "list", "--json"])
            .output();
        match out {
            Ok(o) => {
                let txt = String::from_utf8_lossy(&o.stdout).to_string();
                let stripped = strip_json_prefix(&txt);
                match serde_json::from_str::<AccountListResponse>(stripped) {
                    Ok(resp) => {
                        self.accounts = resp.accounts;
                        if self.selected >= self.accounts.len() {
                            self.selected = 0;
                        }
                        self.status = if self.accounts.is_empty() {
                            "No accounts — press L to sign in".into()
                        } else {
                            format!("{} account(s)", self.accounts.len())
                        };
                    }
                    Err(e) => {
                        self.status = format!("JSON parse failed: {}", e);
                        self.accounts.clear();
                    }
                }
            }
            Err(e) => {
                self.status = format!("Failed to run launcher: {}", e);
                self.accounts.clear();
            }
        }
    }

    // ── start `account sign-in` asynchronously ─────────────
    pub fn start_sign_in(&mut self, launcher: &Path) -> Result<(), String> {
        if self.is_signing_in() {
            return Ok(());
        }
        let mut child: Child = Command::new(launcher)
            .args(["account", "sign-in"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn: {}", e))?;

        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = mpsc::channel::<SignInEvent>();

        // reader: stdout
        let tx_out = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().flatten() {
                let _ = tx_out.send(SignInEvent::Line(line));
            }
        });

        // reader: stderr
        let tx_err = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().flatten() {
                let _ = tx_err.send(SignInEvent::Line(line));
            }
        });

        // waiter: exit
        let tx_wait = tx.clone();
        let waiter = thread::spawn(move || {
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            let _ = tx_wait.send(SignInEvent::Exited(ok));
        });

        self.sign_in = SignInState::Running {
            rx,
            _waiter: waiter,
            output: String::new(),
            finished: None,
        };
        self.status = "Signing in…".into();
        Ok(())
    }

    // ── poll sign-in, returns true if it just finished ─────
    pub fn poll_sign_in(&mut self) -> bool {
        let mut finished = false;
        if let SignInState::Running { rx, output, finished: fin, .. } = &mut self.sign_in {
            while let Ok(evt) = rx.try_recv() {
                match evt {
                    SignInEvent::Line(s) => {
                        output.push_str(&s);
                        output.push('\n');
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

    pub fn finish_sign_in(&mut self, launcher: &Path) {
        self.sign_in = SignInState::Idle;
        self.refresh(launcher);
    }

    // ── select active account ──────────────────────────────
    pub fn select_account(&mut self, launcher: &Path, name: &str) -> Result<(), String> {
        let out = Command::new(launcher)
            .args(["account", "select", name])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            self.refresh(launcher);
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    // ── extract first URL seen in sign-in output ───────────
    pub fn sign_in_url(&self) -> Option<String> {
        if let SignInState::Running { output, .. } = &self.sign_in {
            for word in output.split_whitespace() {
                if word.starts_with("https://") {
                    let cleaned: String = word
                        .trim_matches(|c: char| !c.is_ascii_graphic())
                        .chars()
                        .filter(|&c| c != ',' && c != '.' && c != ')' && c != ']')
                        .collect();
                    return Some(cleaned);
                }
            }
        }
        None
    }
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
pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup = centered_rect(60, 28, area);
    f.render_widget(Clear, popup);

    let block = Block::default().borders(Borders::ALL).title(" Login ");
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let login = &app.login_state;

    if login.is_signing_in() {
        draw_signing_in(f, inner, login);
        return;
    }

    let chunks = Layout::vertical([
        Constraint::Length(1), // spacer
        Constraint::Length(1), // status line
        Constraint::Length(1), // spacer
        Constraint::Min(5),    // accounts list / empty
        Constraint::Length(1), // spacer
        Constraint::Length(1), // buttons
        Constraint::Length(1), // status message
    ])
    .split(inner);

    let (status, color) = if let Some(active) = login.active() {
        (format!("Login as \"{}\"", active.name), Color::Green)
    } else {
        ("Not logged in".to_string(), Color::Red)
    };
    f.render_widget(
        Paragraph::new(status)
            .alignment(Alignment::Center)
            .style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
        chunks[1],
    );

    if login.accounts.is_empty() {
        f.render_widget(
            Paragraph::new("No accounts yet.")
                .alignment(Alignment::Center)
                .style(Style::default().fg(Color::DarkGray)),
            chunks[3],
        );
        f.render_widget(
            Paragraph::new("[Login]")
                .alignment(Alignment::Center)
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            chunks[5],
        );
    } else {
        let items: Vec<ListItem> = login
            .accounts
            .iter()
            .map(|a| {
                let star = if a.selected { "*" } else { " " };
                let state = a
                    .authentication
                    .as_ref()
                    .map(|x| x.state.as_str())
                    .unwrap_or("unknown");
                let text = format!(" {} {} ({})", star, a.name, state);
                let style = if a.selected {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::White)
                };
                ListItem::new(Line::from(Span::styled(text, style)))
            })
            .collect();

        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol(">> ");
        let mut st = ListState::default();
        st.select(Some(login.selected));
        f.render_stateful_widget(list, chunks[3], &mut st);

        f.render_widget(
            Paragraph::new("[S] Switch   [C] Continue   [Enter] Select   [Q] Quit")
                .alignment(Alignment::Center)
                .style(Style::default().fg(Color::Cyan)),
            chunks[5],
        );
    }

    if !login.status.is_empty() {
        f.render_widget(
            Paragraph::new(login.status.clone())
                .alignment(Alignment::Center)
                .style(Style::default().fg(Color::Yellow)),
            chunks[6],
        );
    }
}

fn draw_signing_in(f: &mut Frame, area: Rect, login: &LoginState) {
    let url = login
        .sign_in_url()
        .unwrap_or_else(|| "(waiting for launcher to print URL…)".to_string());
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "Sign-in in progress…",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Open this URL in your browser:",
            Style::default().fg(Color::DarkGray),
        )),
        Line::from(""),
        Line::from(Span::styled(url, Style::default().fg(Color::Cyan))),
        Line::from(""),
        Line::from(Span::styled(
            "Complete the sign-in, then wait.",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    let p = Paragraph::new(text)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true });
    f.render_widget(p, area);
}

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