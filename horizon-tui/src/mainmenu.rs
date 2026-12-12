// src/mainmenu.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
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
    pub mods_btn_rect: Option<Rect>,
    pub folder_btn_rect: Option<Rect>,
    pub edit_btn_rect: Option<Rect>,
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
            mods_btn_rect: None,
            folder_btn_rect: None,
            edit_btn_rect: None,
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
            let mut instances = Vec::new();
            if let Ok(out) = Command::new(&launcher).args(["instance", "list"]).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if !parts.is_empty() {
                        let path = Path::new(parts[0]);
                        let name = path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or(parts[0])
                            .to_string();
                        instances.push(Instance { name });
                    }
                }
            }
            let _ = tx.send(RefreshMsg::Instances(instances));

            let content = load_folder_content(&base_dir, None, SubTab::Mods);
            let _ = tx.send(RefreshMsg::Content(content));

            let _ = tx.send(RefreshMsg::Done);
        });

        self.rx = Some(rx);
    }

    pub fn load_sub_tab(&mut self, _launcher: &Path, base_dir: &Path) {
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
    let mut target_path = base_dir.to_path_buf();
    if let Some(name) = inst_name {
        let home = std::env::var("HOME").unwrap_or_default();
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        
        let paths_to_try = [
            base_dir.join("instances").join(name),
            base_dir.join(".minecraft").join("instances").join(name),
            PathBuf::from(&home).join(".local/share/horizon/instances").join(name),
            PathBuf::from(&appdata).join("horizon/instances").join(name),
        ];
        
        for p in paths_to_try {
            if p.exists() {
                target_path = p;
                break;
            }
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
            let next = all[(idx + 1) % all.len()];
            if next == Tab::Mods {
                app.mod_page_state.show = true;
                if let Some(p) = app.launcher_path.clone() {
                    app.mod_page_state.start_search(&p, "");
                }
                app.menu_state.tab = Tab::Home;
            } else {
                app.menu_state.tab = next;
            }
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
    if let Some(rect) = app.menu_state.mods_btn_rect {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            app.menu_state.tab = Tab::Home;
            app.menu_state.sub_tab = SubTab::Mods;
            if let Some(p) = app.launcher_path.clone() {
                app.menu_state.load_sub_tab(&p, &app.base_dir);
            }
            return;
        }
    }
    if let Some(rect) = app.menu_state.folder_btn_rect {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            if let Some(_p) = app.launcher_path.clone() {
                let inst_name = app.menu_state.instances.get(app.menu_state.selected_instance).map(|i| i.name.clone()).unwrap_or_default();
                let path = app.base_dir.join("instances").join(inst_name);
                #[cfg(target_os = "linux")]
                let _ = Command::new("xdg-open").arg(&path).spawn();
                #[cfg(target_os = "macos")]
                let _ = Command::new("open").arg(&path).spawn();
                #[cfg(target_os = "windows")]
                let _ = Command::new("cmd").args(["/C", "start", &path.to_string_lossy()]).spawn();
            }
            return;
        }
    }
    if let Some(rect) = app.menu_state.edit_btn_rect {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            // Edit action
            return;
        }
    }
    if let Some(rect) = app.menu_state.folder_btn_rect {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            if let Some(p) = app.launcher_path.clone() {
                let inst_name = app.menu_state.instances.get(app.menu_state.selected_instance).map(|i| i.name.clone()).unwrap_or_default();
                let path = app.base_dir.join("instances").join(inst_name);
                #[cfg(target_os = "linux")]
                let _ = Command::new("xdg-open").arg(&path).spawn();
                #[cfg(target_os = "macos")]
                let _ = Command::new("open").arg(&path).spawn();
                #[cfg(target_os = "windows")]
                let _ = Command::new("cmd").args(["/C", "start", &path.to_string_lossy()]).spawn();
            }
            return;
        }
    }
    if let Some(rect) = app.menu_state.edit_btn_rect {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            // Edit action
            return;
        }
    }
    for (i, rect) in app.menu_state.tab_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            let tabs = Tab::all();
            if i < tabs.len() { 
                if tabs[i] == Tab::Mods {
                    app.mod_page_state.show = true;
                    if let Some(p) = app.launcher_path.clone() {
                        app.mod_page_state.start_search(&p, "");
                    }
                    app.menu_state.tab = Tab::Home;
                } else {
                    app.menu_state.tab = tabs[i]; 
                }
            }
            return;
        }
    }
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
    if app.mod_page_state.show {
        crate::modpage::draw(f, app);
        if app.install_state.open {
            crate::installmod::draw(f, app);
        }
        if app.dex_state.open {
            crate::modpage_dex::draw(f, app);
        }
        return;
    }
    let theme = &app.theme;
    let area = f.area();

    // Forcefully clear the whole screen to prevent artifacts
    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let popup = centered_rect(85, 85, area);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg))
        .title(Span::styled(" Horizon Launcher ", Style::default().fg(theme.accent_text).bg(theme.accent)))
        .title_alignment(Alignment::Left);
    
    let inner_area = block.inner(popup);
    f.render_widget(block, popup);

    let chunks = Layout::horizontal([
        Constraint::Length(28), // Sidebar
        Constraint::Min(0),     // Main content
    ]).split(inner_area);

    // ── Sidebar (Instances) ─────────────────────────────────
    // Sidebar (Instances)
    let side_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .title(Span::styled(" INSTANCES ", Style::default().fg(theme.fg)))
        .title_alignment(Alignment::Left);
    let side_inner = side_block.inner(chunks[0]);
    f.render_widget(side_block, chunks[0]);

    let sidebar_chunks = Layout::vertical([
        Constraint::Length(1), // Spacer
        Constraint::Min(5),    // List
    ]).split(side_inner);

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

            ListItem::new(Line::from(Span::styled(format!(" {} ", inst.name), style)))
        }).collect();

        let mut list_state = ListState::default();
        list_state.select(Some(app.menu_state.selected_instance));
        f.render_stateful_widget(List::new(instance_items), sidebar_chunks[1], &mut list_state);
    }

    // ── Main Area ───────────────────────────────────────────
    let main_area = chunks[1];
    let main_chunks = Layout::vertical([
        Constraint::Length(3), // Top tabs
        Constraint::Min(0),    // Inner Panel
    ]).split(main_area);

    // 1. Top Tabs
    let top_tab_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));
    let top_tab_inner = top_tab_block.inner(main_chunks[0]);
    f.render_widget(top_tab_block, main_chunks[0]);

    // 2. Inner Panel
    let inner_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));
    let inner_area = inner_block.inner(main_chunks[1]);
    f.render_widget(inner_block, main_chunks[1]);

    let inner_chunks = Layout::vertical([
        Constraint::Length(3), // Title & Buttons
        Constraint::Length(2), // Sub tabs
        Constraint::Min(0),    // Content list
    ]).split(inner_area);

    let mut tab_spans = Vec::new();
    app.menu_state.tab_rects.clear();
    
    let mut current_x = top_tab_inner.x;
    for tab in Tab::all() {
        let text = format!(" {} ", tab.label());
        let style = if app.menu_state.tab == tab {
            Style::default().fg(theme.accent_text).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg)
        };
        
        let width = text.len() as u16;
        app.menu_state.tab_rects.push(Rect { x: current_x, y: top_tab_inner.y, width, height: 1 });
        current_x += width;

        tab_spans.push(Span::styled(text, style));
    }
    f.render_widget(Paragraph::new(Line::from(tab_spans)), top_tab_inner);

    // 2. Title & Action Buttons
    let title_chunks = Layout::horizontal([
        Constraint::Min(20),
        Constraint::Length(23), // Prepare & Play Box
        Constraint::Length(3),  // Mods (Instance)
        Constraint::Length(3),  // Open Folder
        Constraint::Length(3),  // Edit
    ]).split(inner_chunks[0]);

    f.render_widget(
        Paragraph::new(" Horizon\n You haven't played this yet. Press Play to start.")
            .style(Style::default().fg(theme.fg))
            .alignment(Alignment::Left),
        title_chunks[0]
    );

    let play_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));
    let play_inner = play_block.inner(title_chunks[1]);
    f.render_widget(play_block, title_chunks[1]);

    f.render_widget(
        Paragraph::new(" Prepare & play ")
            .alignment(Alignment::Center)
            .style(Style::default().fg(theme.accent_text).bg(theme.accent).add_modifier(Modifier::BOLD)),
        play_inner
    );

    // Mods Button (Instance)
    let mods_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let mods_inner = mods_block.inner(title_chunks[2]);
    f.render_widget(mods_block, title_chunks[2]);
    f.render_widget(Paragraph::new("M").alignment(Alignment::Center).style(Style::default().fg(theme.accent_text).bg(theme.accent)), mods_inner);
    app.menu_state.mods_btn_rect = Some(title_chunks[2]);

    // Open Folder Button
    let folder_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let folder_inner = folder_block.inner(title_chunks[3]);
    f.render_widget(folder_block, title_chunks[3]);
    f.render_widget(Paragraph::new("F").alignment(Alignment::Center).style(Style::default().fg(theme.fg)), folder_inner);
    app.menu_state.folder_btn_rect = Some(title_chunks[3]);

    // Edit Button
    let edit_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let edit_inner = edit_block.inner(title_chunks[4]);
    f.render_widget(edit_block, title_chunks[4]);
    f.render_widget(Paragraph::new("E").alignment(Alignment::Center).style(Style::default().fg(theme.fg)), edit_inner);
    app.menu_state.edit_btn_rect = Some(title_chunks[4]);

    // 3. Sub Tabs
    let sub_tab_block = Block::default().borders(Borders::BOTTOM).border_style(Style::default().fg(theme.border));
    let sub_tab_inner = sub_tab_block.inner(inner_chunks[1]);
    f.render_widget(sub_tab_block, inner_chunks[1]);

    let mut sub_spans = Vec::new();
    app.menu_state.sub_tab_rects.clear();
    
    let mut curr_sub_x = sub_tab_inner.x;
    for st in SubTab::all() {
        let text = format!(" {} ", st.label());
        let style = if app.menu_state.sub_tab == st {
            Style::default().fg(theme.accent_text).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg)
        };
        
        let width = text.len() as u16;
        app.menu_state.sub_tab_rects.push(Rect { x: curr_sub_x, y: sub_tab_inner.y, width, height: 1 });
        curr_sub_x += width;

        sub_spans.push(Span::styled(text, style));
    }
    f.render_widget(Paragraph::new(Line::from(sub_spans)), sub_tab_inner);

    // 4. Content List
    if app.menu_state.loading && app.menu_state.content_list.is_empty() {
        f.render_widget(
            Paragraph::new(" Loading directory…").style(Style::default().fg(theme.muted)),
            inner_chunks[2]
        );
    } else if app.menu_state.content_list.is_empty() {
        f.render_widget(
            Paragraph::new(" No files found in this directory. ")
                .style(Style::default().fg(theme.muted)),
            inner_chunks[2]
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
        f.render_stateful_widget(List::new(content_items), inner_chunks[2], &mut list_state);
    }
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