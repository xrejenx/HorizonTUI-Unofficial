// src/mainmenu.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame,
};
use crossterm::event::KeyCode;
use std::path::{Path, PathBuf};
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
        vec![Tab::Home, Tab::Mods, Tab::Servers, Tab::Wardrobe, Tab::Shop, Tab::Versions]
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

#[derive(PartialEq, Clone, Copy)]
pub enum SubTab {
    Mods,
    Worlds,
    SavedServers,
    ResourcePacks,
    Shaders,
    Screenshots,
    Log,
}

impl SubTab {
    pub fn all() -> Vec<SubTab> {
        vec![
            SubTab::Mods, SubTab::Worlds, SubTab::SavedServers, 
            SubTab::ResourcePacks, SubTab::Shaders, SubTab::Screenshots, SubTab::Log
        ]
    }
    pub fn label(&self) -> &'static str {
        match self {
            SubTab::Mods => "Installed mods",
            SubTab::Worlds => "Worlds",
            SubTab::SavedServers => "Saved servers",
            SubTab::ResourcePacks => "Resource packs",
            SubTab::Shaders => "Shaders",
            SubTab::Screenshots => "Screenshots",
            SubTab::Log => "Log",
        }
    }
    pub fn folder_name(&self) -> &'static str {
        match self {
            SubTab::Mods => "mods",
            SubTab::Worlds => "saves",
            SubTab::ResourcePacks => "resourcepacks",
            SubTab::Shaders => "shaderpacks",
            SubTab::Screenshots => "screenshots",
            _ => "",
        }
    }
}

pub struct Instance {
    pub name: String,
}

enum RefreshMsg {
    Instances(Vec<Instance>),
    Content(Vec<String>),
    Done,
}

pub struct MainMenuState {
    pub tab: Tab,
    pub sub_tab: SubTab,
    pub instances: Vec<Instance>,
    pub selected_instance: usize,
    pub content_list: Vec<String>,
    pub selected_content: usize,
    pub tab_rects: Vec<Rect>,
    pub sub_tab_rects: Vec<Rect>,
    pub instance_rects: Vec<Rect>,
    pub loading: bool,
    rx: Option<Receiver<RefreshMsg>>,
}

impl Default for MainMenuState {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            sub_tab: SubTab::Mods,
            instances: Vec::new(),
            selected_instance: 0,
            content_list: Vec::new(),
            selected_content: 0,
            tab_rects: Vec::new(),
            sub_tab_rects: Vec::new(),
            instance_rects: Vec::new(),
            loading: false,
            rx: None,
        }
    }
}

impl MainMenuState {
    pub fn start_refresh(&mut self, launcher: &Path, base_dir: &Path) {
        if self.rx.is_some() { return; }
        self.loading = true;
        self.instances.clear();
        self.content_list.clear();
        self.selected_instance = 0;

        let launcher = launcher.to_path_buf();
        let base_dir = base_dir.to_path_buf();
        let (tx, rx) = mpsc::channel::<RefreshMsg>();

        thread::spawn(move || {
            // 1. Fetch Instances via launcher
            let mut instances = Vec::new();
            if let Ok(out) = Command::new(&launcher).args(["instance", "list"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if !parts.is_empty() {
                        instances.push(Instance { name: parts[0].to_string() });
                    }
                }
            }
            let _ = tx.send(RefreshMsg::Instances(instances));

            // 2. Load initial folder contents (defaults to generic base_dir if no instance selected)
            let content = load_folder_content(&base_dir, None, SubTab::Mods);
            let _ = tx.send(RefreshMsg::Content(content));

            let _ = tx.send(RefreshMsg::Done);
        });

        self.rx = Some(rx);
    }

    pub fn load_sub_tab(&mut self, launcher: &Path, base_dir: &Path) {
        if self.rx.is_some() { return; }
        self.loading = true;
        self.content_list.clear();
        self.selected_content = 0;

        let base_dir = base_dir.to_path_buf();
        let inst_name = self.instances.get(self.selected_instance).map(|i| i.name.clone());
        let sub_tab = self.sub_tab;
        let (tx, rx) = mpsc::channel::<RefreshMsg>();

        thread::spawn(move || {
            let content = load_folder_content(&base_dir, inst_name.as_deref(), sub_tab);
            let _ = tx.send(RefreshMsg::Content(content));
            let _ = tx.send(RefreshMsg::Done);
        });

        self.rx = Some(rx);
    }

    pub fn poll_refresh(&mut self) -> bool {
        if self.rx.is_none() { return false; }
        let mut done = false;
        loop {
            let msg = self.rx.as_ref().unwrap().try_recv();
            match msg {
                Ok(RefreshMsg::Instances(v)) => {
                    self.instances = v;
                    if self.selected_instance >= self.instances.len() { self.selected_instance = 0; }
                }
                Ok(RefreshMsg::Content(v)) => {
                    self.content_list = v;
                    if self.selected_content >= self.content_list.len() { self.selected_content = 0; }
                }
                Ok(RefreshMsg::Done) => { done = true; break; }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => { done = true; break; }
            }
        }
        if done {
            self.rx = None;
            self.loading = false;
        }
        done
    }
}

fn load_folder_content(base_dir: &Path, inst_name: Option<&str>, sub_tab: SubTab) -> Vec<String> {
    // Determine the instance path. If no instance selected, try generic .minecraft in base_dir.
    let mut target_path = base_dir.to_path_buf();
    if let Some(name) = inst_name {
        let inst_path = base_dir.join("instances").join(name);
        if inst_path.exists() {
            target_path = inst_path;
        }
    }

    let mut list = Vec::new();
    
    if sub_tab == SubTab::SavedServers {
        let srv_file = target_path.join("servers.dat");
        if srv_file.exists() { list.push("servers.dat".to_string()); }
        return list;
    }

    if sub_tab == SubTab::Log {
        let log_file = target_path.join("logs").join("latest.log");
        if log_file.exists() { list.push("latest.log".to_string()); }
        return list;
    }

    let folder = target_path.join(sub_tab.folder_name());
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if !name.starts_with('.') {
                    list.push(name.to_string());
                }
            }
        }
    }
    list.sort();
    list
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
        KeyCode::Char('[') => {
            let all = SubTab::all();
            let idx = all.iter().position(|t| *t == app.menu_state.sub_tab).unwrap_or(0);
            app.menu_state.sub_tab = all[(idx + all.len() - 1) % all.len()];
            if let Some(p) = app.launcher_path.clone() {
                app.menu_state.load_sub_tab(&p, &app.base_dir);
            }
        }
        KeyCode::Char(']') => {
            let all = SubTab::all();
            let idx = all.iter().position(|t| *t == app.menu_state.sub_tab).unwrap_or(0);
            app.menu_state.sub_tab = all[(idx + 1) % all.len()];
            if let Some(p) = app.launcher_path.clone() {
                app.menu_state.load_sub_tab(&p, &app.base_dir);
            }
        }
        KeyCode::Up => {
            if !app.menu_state.instances.is_empty() {
                app.menu_state.selected_instance = (app.menu_state.selected_instance + app.menu_state.instances.len() - 1) % app.menu_state.instances.len();
                if let Some(p) = app.launcher_path.clone() {
                    app.menu_state.load_sub_tab(&p, &app.base_dir);
                }
            }
        }
        KeyCode::Down => {
            if !app.menu_state.instances.is_empty() {
                app.menu_state.selected_instance = (app.menu_state.selected_instance + 1) % app.menu_state.instances.len();
                if let Some(p) = app.launcher_path.clone() {
                    app.menu_state.load_sub_tab(&p, &app.base_dir);
                }
            }
        }
        _ => {}
    }
}

pub fn handle_scroll(app: &mut App, delta: i32) {
    if app.menu_state.content_list.is_empty() { return; }
    let len = app.menu_state.content_list.len();
    if delta > 0 {
        app.menu_state.selected_content = (app.menu_state.selected_content + 1) % len;
    } else {
        app.menu_state.selected_content = (app.menu_state.selected_content + len - 1) % len;
    }
}

pub fn handle_click(app: &mut App, x: u16, y: u16) {
    // Top Tabs
    for (i, rect) in app.menu_state.tab_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            let tabs = Tab::all();
            if i < tabs.len() { app.menu_state.tab = tabs[i]; }
            return;
        }
    }
    // Sub Tabs
    for (i, rect) in app.menu_state.sub_tab_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            let sub_tabs = SubTab::all();
            if i < sub_tabs.len() {
                app.menu_state.sub_tab = sub_tabs[i];
                if let Some(p) = app.launcher_path.clone() {
                    app.menu_state.load_sub_tab(&p, &app.base_dir);
                }
            }
            return;
        }
    }
    // Instances
    for (i, rect) in app.menu_state.instance_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            app.menu_state.selected_instance = i;
            if let Some(p) = app.launcher_path.clone() {
                app.menu_state.load_sub_tab(&p, &app.base_dir);
            }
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

    // Global background
    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    // Outer border framing the app
    let app_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .title(Span::styled(" Horizon Launcher ", Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)))
        .title_alignment(Alignment::Left);
    
    let inner_area = app_block.inner(area);
    f.render_widget(app_block, area);

    let chunks = Layout::horizontal([
        Constraint::Length(35), // Sidebar
        Constraint::Min(0),     // Main content
    ]).split(inner_area);

    // ── Sidebar (Instances) ─────────────────────────────────
    let side_block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(theme.border));
    let side_inner = side_block.inner(chunks[0]);
    f.render_widget(side_block, chunks[0]);

    let sidebar_chunks = Layout::vertical([
        Constraint::Length(2), // Header
        Constraint::Min(5),    // List
    ]).split(side_inner);

    f.render_widget(
        Paragraph::new(" INSTANCES ")
            .style(Style::default().fg(theme.muted).add_modifier(Modifier::BOLD)),
        sidebar_chunks[0],
    );

    app.menu_state.instance_rects.clear();
    if app.menu_state.loading && app.menu_state.instances.is_empty() {
        f.render_widget(
            Paragraph::new(" Loading… ").style(Style::default().fg(theme.muted)),
            sidebar_chunks[1],
        );
    } else if app.menu_state.instances.is_empty() {
        f.render_widget(
            Paragraph::new(" (none) ").style(Style::default().fg(theme.muted)),
            sidebar_chunks[1],
        );
    } else {
        let instance_items: Vec<ListItem> = app.menu_state.instances.iter().enumerate().map(|(i, inst)| {
            let is_selected = i == app.menu_state.selected_instance;
            let style = if is_selected {
                Style::default().fg(theme.accent_text).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };
            
            let item_rect = Rect {
                x: sidebar_chunks[1].x,
                y: sidebar_chunks[1].y + i as u16,
                width: sidebar_chunks[1].width,
                height: 1,
            };
            app.menu_state.instance_rects.push(item_rect);

            ListItem::new(Line::from(Span::styled(format!("  {} ", inst.name), style)))
        }).collect();

        let mut list_state = ListState::default();
        list_state.select(Some(app.menu_state.selected_instance));
        f.render_stateful_widget(List::new(instance_items), sidebar_chunks[1], &mut list_state);
    }

    // ── Main Area ───────────────────────────────────────────
    let main_area = chunks[1];
    let main_chunks = Layout::vertical([
        Constraint::Length(3), // Top tabs
        Constraint::Length(4), // Title & Buttons
        Constraint::Length(2), // Sub tabs
        Constraint::Min(0),    // Content list
    ]).split(main_area);

    // 1. Top Tabs
    let top_bar_layout = Layout::horizontal([
        Constraint::Length(14), Constraint::Length(14), Constraint::Length(14),
        Constraint::Length(14), Constraint::Length(14), Constraint::Length(14),
        Constraint::Min(0),
    ]).split(main_chunks[0]);

    app.menu_state.tab_rects.clear();
    for (i, tab) in Tab::all().iter().enumerate() {
        if i >= top_bar_layout.len() { break; }
        let is_active = app.menu_state.tab == *tab;
        app.menu_state.tab_rects.push(top_bar_layout[i]);
        
        let text = if is_active {
            format!("-[ {} ]---", tab.label())
        } else {
            format!("  {}  ", tab.label())
        };
        
        let style = if is_active {
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };

        f.render_widget(
            Paragraph::new(text).alignment(Alignment::Center).style(style),
            top_bar_layout[i],
        );
    }

    // 2. Title & Action Buttons (Prepare & Play)
    if app.menu_state.tab == Tab::Home || app.menu_state.tab == Tab::Versions {
        let title_chunks = Layout::horizontal([
            Constraint::Min(20),
            Constraint::Length(25), // Prepare & Play
        ]).split(main_chunks[1]);

        f.render_widget(
            Paragraph::new(" Horizon\n You haven't played this yet. Press Play to start.")
                .style(Style::default().fg(theme.fg))
                .alignment(Alignment::Left),
            title_chunks[0]
        );

        // Fake Action Button
        let btn_area = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(18),
        ]).split(title_chunks[1])[1];

        f.render_widget(
            Paragraph::new(" Prepare & play ")
                .alignment(Alignment::Center)
                .style(Style::default().fg(theme.accent_text).bg(theme.accent).add_modifier(Modifier::BOLD)),
            Rect { x: btn_area.x, y: btn_area.y + 1, width: btn_area.width, height: 1 }
        );
    }

    // 3. Sub Tabs
    let sub_tab_layout = Layout::horizontal([
        Constraint::Length(18), Constraint::Length(12), Constraint::Length(16),
        Constraint::Length(16), Constraint::Length(12), Constraint::Length(14),
        Constraint::Min(0),
    ]).split(main_chunks[2]);

    app.menu_state.sub_tab_rects.clear();
    for (i, st) in SubTab::all().iter().enumerate() {
        if i >= sub_tab_layout.len() { break; }
        let is_active = app.menu_state.sub_tab == *st;
        app.menu_state.sub_tab_rects.push(sub_tab_layout[i]);

        let text = if is_active {
            format!("== {} ==", st.label())
        } else {
            format!("  {}  ", st.label())
        };

        let style = if is_active {
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };

        f.render_widget(
            Paragraph::new(text).alignment(Alignment::Center).style(style),
            sub_tab_layout[i],
        );
    }

    // 4. Content
    if app.menu_state.loading && app.menu_state.content_list.is_empty() {
        f.render_widget(
            Paragraph::new(" Loading directory…").style(Style::default().fg(theme.muted)),
            main_chunks[3]
        );
    } else if app.menu_state.content_list.is_empty() {
        f.render_widget(
            Paragraph::new(" No files found in this directory. ")
                .style(Style::default().fg(theme.muted)),
            main_chunks[3]
        );
    } else {
        let content_items: Vec<ListItem> = app.menu_state.content_list.iter().enumerate().map(|(i, item)| {
            let is_selected = i == app.menu_state.selected_content;
            let style = if is_selected {
                Style::default().fg(theme.accent_text).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(Line::from(Span::styled(format!("  {} ", item), style)))
        }).collect();

        let mut list_state = ListState::default();
        list_state.select(Some(app.menu_state.selected_content));
        f.render_stateful_widget(List::new(content_items), main_chunks[3], &mut list_state);
    }
}