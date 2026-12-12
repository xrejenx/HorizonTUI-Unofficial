// src/mainmenu.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};
use crossterm::event::KeyCode;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use crate::App;

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    Home,
    Mods,
    Servers,
    Wardrobe,
    Shop,
    Versions,
}

impl Tab {
    pub fn all() -> Vec<Tab> {
        vec![
            Tab::Home,
            Tab::Mods,
            Tab::Servers,
            Tab::Wardrobe,
            Tab::Shop,
            Tab::Versions,
        ]
    }
    pub fn label(&self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Mods => "Mods",
            Tab::Servers => "Servers",
            Tab::Wardrobe => "Wardrobe",
            Tab::Shop => "Shop",
            Tab::Versions => "Versions",
        }
    }
}

#[derive(Clone)]
pub struct Instance {
    pub name: String,
}

enum RefreshMsg {
    Instances(Vec<Instance>),
    Installed(Vec<String>),
    Available(Vec<String>),
    Done,
}

pub struct MainMenuState {
    pub tab: Tab,
    pub instances: Vec<Instance>,
    pub selected_instance: usize,
    pub version_list: Vec<String>,
    pub installed_versions: Vec<String>,
    pub tab_rects: Vec<Rect>,
    pub instance_rects: Vec<Rect>,
    pub loading: bool,
    rx: Option<Receiver<RefreshMsg>>,
}

impl Default for MainMenuState {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            instances: Vec::new(),
            selected_instance: 0,
            version_list: Vec::new(),
            installed_versions: Vec::new(),
            tab_rects: Vec::new(),
            instance_rects: Vec::new(),
            loading: false,
            rx: None,
        }
    }
}

impl MainMenuState {
    /// Spawns the launcher data fetch on a background thread.
    /// Returns immediately; call `poll_refresh()` to drain results.
    pub fn start_refresh(&mut self, launcher: &Path) {
        if self.rx.is_some() {
            return;
        }
        self.loading = true;
        self.instances.clear();
        self.version_list.clear();
        self.installed_versions.clear();
        self.selected_instance = 0;

        let launcher = launcher.to_path_buf();
        let (tx, rx) = mpsc::channel::<RefreshMsg>();

        thread::spawn(move || {
            // 1. Instances
            if let Ok(out) = Command::new(&launcher).args(["instance", "list"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut v = Vec::new();
                for line in text.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if !parts.is_empty() {
                        v.push(Instance {
                            name: parts[0].to_string(),
                        });
                    }
                }
                let _ = tx.send(RefreshMsg::Instances(v));
            }

            // 2. Installed versions
            if let Ok(out) = Command::new(&launcher)
                .args(["versions", "--installed"])
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                let v: Vec<String> = text
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.trim().to_string())
                    .collect();
                let _ = tx.send(RefreshMsg::Installed(v));
            }

            // 3. Available versions (this is the slow/network one)
            if let Ok(out) = Command::new(&launcher).args(["versions"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                let v: Vec<String> = text
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.trim().to_string())
                    .collect();
                let _ = tx.send(RefreshMsg::Available(v));
            }

            let _ = tx.send(RefreshMsg::Done);
        });

        self.rx = Some(rx);
    }

    /// Non-blocking drain. Returns true once the background work finished.
    pub fn poll_refresh(&mut self) -> bool {
        if self.rx.is_none() {
            return false;
        }
        let mut done = false;
        loop {
            let msg = self.rx.as_ref().unwrap().try_recv();
            match msg {
                Ok(RefreshMsg::Instances(v)) => {
                    self.instances = v;
                    if self.selected_instance >= self.instances.len() {
                        self.selected_instance = 0;
                    }
                }
                Ok(RefreshMsg::Installed(v)) => self.installed_versions = v,
                Ok(RefreshMsg::Available(v)) => self.version_list = v,
                Ok(RefreshMsg::Done) => {
                    done = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }
        if done {
            self.rx = None;
            self.loading = false;
        }
        done
    }
}

// ─────────────────────────────────────────────────────────────
// Input Handling
// ─────────────────────────────────────────────────────────────
pub fn handle_key(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Char('q') | KeyCode::Esc => app.quit(),
        KeyCode::Tab => {
            let all = Tab::all();
            let idx = all.iter().position(|t| *t == app.menu_state.tab).unwrap_or(0);
            app.menu_state.tab = all[(idx + 1) % all.len()];
        }
        KeyCode::Up => {
            if !app.menu_state.instances.is_empty() {
                app.menu_state.selected_instance = (app.menu_state.selected_instance
                    + app.menu_state.instances.len()
                    - 1)
                    % app.menu_state.instances.len();
            }
        }
        KeyCode::Down => {
            if !app.menu_state.instances.is_empty() {
                app.menu_state.selected_instance = (app.menu_state.selected_instance + 1)
                    % app.menu_state.instances.len();
            }
        }
        KeyCode::Enter => {
            // TODO: Launch instance
        }
        _ => {}
    }
}

pub fn handle_click(app: &mut App, x: u16, y: u16) {
    // Check tabs
    for (i, rect) in app.menu_state.tab_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            let tabs = Tab::all();
            if i < tabs.len() {
                app.menu_state.tab = tabs[i];
                return;
            }
        }
    }

    // Check instances
    for (i, rect) in app.menu_state.instance_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            app.menu_state.selected_instance = i;
            return;
        }
    }
}

// ─────────────────────────────────────────────────────────────
// Draw
// ─────────────────────────────────────────────────────────────
pub fn draw(f: &mut Frame, app: &mut App) {
    let theme = &app.theme;
    let area = f.area();

    // Global background — full redraw each frame
    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let chunks = Layout::horizontal([
        Constraint::Length(30), // Sidebar
        Constraint::Min(0),     // Main content
    ])
    .split(area);

    // ── Sidebar ──────────────────────────────────────────────
    let sidebar_area = chunks[0];
    let side_block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(theme.border))
        .title(" Horizon ");
    let side_inner = side_block.inner(sidebar_area);
    f.render_widget(side_block, sidebar_area);

    let sidebar_chunks = Layout::vertical([
        Constraint::Length(3), // Spacing
        Constraint::Length(1), // Header
        Constraint::Min(5),    // Instance list
        Constraint::Length(3), // Footer
    ])
    .split(side_inner);

    f.render_widget(
        Paragraph::new(" INSTANCES ")
            .style(Style::default().fg(theme.muted).add_modifier(Modifier::BOLD)),
        sidebar_chunks[1],
    );

    app.menu_state.instance_rects.clear();
    if app.menu_state.loading && app.menu_state.instances.is_empty() {
        f.render_widget(
            Paragraph::new(" Loading… ").style(Style::default().fg(theme.muted)),
            sidebar_chunks[2],
        );
    } else if app.menu_state.instances.is_empty() {
        f.render_widget(
            Paragraph::new(" (none) ").style(Style::default().fg(theme.muted)),
            sidebar_chunks[2],
        );
    } else {
        let instance_items: Vec<ListItem> = app
            .menu_state
            .instances
            .iter()
            .enumerate()
            .map(|(i, inst)| {
                let is_selected = i == app.menu_state.selected_instance;
                let style = if is_selected {
                    Style::default()
                        .fg(theme.accent_text)
                        .bg(theme.accent)
                } else {
                    Style::default().fg(theme.fg)
                };

                let item_rect = Rect {
                    x: sidebar_chunks[2].x,
                    y: sidebar_chunks[2].y + i as u16,
                    width: sidebar_chunks[2].width,
                    height: 1,
                };
                app.menu_state.instance_rects.push(item_rect);

                ListItem::new(Line::from(Span::styled(
                    format!("  {} ", inst.name),
                    style,
                )))
            })
            .collect();

        let mut list_state = ListState::default();
        list_state.select(Some(app.menu_state.selected_instance));
        f.render_stateful_widget(
            List::new(instance_items),
            sidebar_chunks[2],
            &mut list_state,
        );
    }

    // ── Top Bar ──────────────────────────────────────────────
    let main_area = chunks[1];
    let main_chunks = Layout::vertical([
        Constraint::Length(3), // Top bar
        Constraint::Min(0),    // Content
    ])
    .split(main_area);

    let top_bar_layout = Layout::horizontal([
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Min(0),
    ])
    .split(main_chunks[0]);

    app.menu_state.tab_rects.clear();
    for (i, tab) in Tab::all().iter().enumerate() {
        if i >= top_bar_layout.len() {
            break;
        }
        let is_active = app.menu_state.tab == *tab;
        let style = if is_active {
            Style::default()
                .fg(theme.accent_text)
                .bg(theme.accent)
        } else {
            Style::default().fg(theme.fg)
        };

        app.menu_state.tab_rects.push(top_bar_layout[i]);

        f.render_widget(
            Paragraph::new(format!(" {} ", tab.label()))
                .alignment(Alignment::Center)
                .style(style),
            top_bar_layout[i],
        );
    }

    // ── Content ──────────────────────────────────────────────
    let content_area = main_chunks[1];
    match app.menu_state.tab {
        Tab::Home => draw_home(f, content_area, app, theme),
        Tab::Versions => draw_versions(f, content_area, app, theme),
        _ => {
            f.render_widget(
                Paragraph::new("Coming soon...")
                    .alignment(Alignment::Center)
                    .style(Style::default().fg(theme.muted)),
                content_area,
            );
        }
    }
}

fn draw_home(f: &mut Frame, area: Rect, app: &App, theme: &crate::Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Min(5),
    ])
    .split(area);

    f.render_widget(
        Paragraph::new(" Home ")
            .style(Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)),
        chunks[0],
    );

    if app.menu_state.loading && app.menu_state.instances.is_empty() {
        f.render_widget(
            Paragraph::new("Loading instances…")
                .alignment(Alignment::Center)
                .style(Style::default().fg(theme.muted)),
            chunks[1],
        );
        return;
    }

    if let Some(inst) = app
        .menu_state
        .instances
        .get(app.menu_state.selected_instance)
    {
        f.render_widget(
            Paragraph::new(format!("Selected: {}", inst.name))
                .style(Style::default().fg(theme.fg)),
            chunks[1],
        );
        f.render_widget(
            Paragraph::new("Press [Enter] to launch")
                .style(Style::default().fg(theme.muted)),
            chunks[2],
        );
    } else {
        f.render_widget(
            Paragraph::new("No instances found.")
                .style(Style::default().fg(theme.muted)),
            chunks[1],
        );
    }
}

fn draw_versions(f: &mut Frame, area: Rect, app: &App, theme: &crate::Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(5),
    ])
    .split(area);

    f.render_widget(
        Paragraph::new(" Installed ")
            .style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
        chunks[0],
    );

    let installed_items: Vec<ListItem> = app
        .menu_state
        .installed_versions
        .iter()
        .map(|v| ListItem::new(format!("  {}", v)).style(Style::default().fg(theme.fg)))
        .collect();

    f.render_widget(List::new(installed_items), chunks[1]);

    f.render_widget(
        Paragraph::new(" Available ")
            .style(Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
        chunks[2],
    );

    if app.menu_state.loading && app.menu_state.version_list.is_empty() {
        f.render_widget(
            Paragraph::new("Loading versions…")
                .style(Style::default().fg(theme.muted)),
            chunks[3],
        );
    } else {
        let available_items: Vec<ListItem> = app
            .menu_state
            .version_list
            .iter()
            .map(|v| ListItem::new(format!("  {}", v)).style(Style::default().fg(theme.fg)))
            .collect();

        f.render_widget(List::new(available_items), chunks[3]);
    }
}