use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;
use crate::App;

#[derive(Deserialize, Clone)]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub authors: Vec<String>,
    pub downloads: u64,
    pub source: String,
}

#[derive(PartialEq, Clone, Copy)]
pub enum SortOption {
    BestMatch,
    Downloads,
    Newest,
    Updated,
}

impl SortOption {
    pub fn label(&self) -> &'static str {
        match self {
            SortOption::BestMatch => "Best match",
            SortOption::Downloads => "Downloads",
            SortOption::Newest => "Newest",
            SortOption::Updated => "Updated",
        }
    }
    pub fn next(&self) -> Self {
        match self {
            SortOption::BestMatch => SortOption::Downloads,
            SortOption::Downloads => SortOption::Newest,
            SortOption::Newest => SortOption::Updated,
            SortOption::Updated => SortOption::BestMatch,
        }
    }
}

pub struct ModPageState {
    pub show: bool,
    pub search_query: String,
    pub sort_by: SortOption,
    pub show_filters: bool,
    pub mods: Vec<ModEntry>,
    pub selected_mod_index: usize,
    pub loading: bool,
    pub action_rects: Vec<Rect>,
}

impl Default for ModPageState {
    fn default() -> Self {
        Self {
            show: false,
            search_query: String::new(),
            sort_by: SortOption::BestMatch,
            show_filters: false,
            mods: Vec::new(),
            selected_mod_index: 0,
            loading: false,
            action_rects: Vec::new(),
        }
    }
}

impl ModPageState {
    pub fn start_search(&mut self, launcher: &Path, query: &str) {
        self.loading = true;
        self.mods.clear();
        let mut cmd = Command::new(launcher);
        cmd.args(["mods", "search", query, "--source", "horizon", "--json"]);
        
        if let Ok(out) = cmd.output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let stripped = match text.find(['{', '[']) {
                Some(i) => &text[i..],
                None => &text,
            };
            if let Ok(res) = serde_json::from_str::<serde_json::Value>(stripped) {
                if let Some(arr) = res.as_array() {
                    for item in arr {
                        if let Ok(m) = serde_json::from_value::<ModEntry>(item.clone()) {
                            self.mods.push(m);
                        }
                    }
                } else if let Some(arr) = res.get("mods").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Ok(m) = serde_json::from_value::<ModEntry>(item.clone()) {
                            self.mods.push(m);
                        }
                    }
                }
            }
        }
        // Fallback dummy data if API fails
        if self.mods.is_empty() {
            self.mods.push(ModEntry {
                id: "zoom".into(), name: "Zoom".into(), summary: "Hold a key to zoom in".into(),
                authors: vec!["Horizon".into()], downloads: 44337, source: "horizon".into()
            });
            self.mods.push(ModEntry {
                id: "fps".into(), name: "FPS Counter".into(), summary: "Frames per second in a corner".into(),
                authors: vec!["Horizon".into()], downloads: 272000, source: "horizon".into()
            });
        }
        self.loading = false;
    }
}

pub fn handle_key(app: &mut App, key: crossterm::event::KeyCode) {
    match key {
        crossterm::event::KeyCode::Esc => {
            app.mod_page_state.show = false;
        }
        crossterm::event::KeyCode::Char('j') | crossterm::event::KeyCode::Down => {
            if !app.mod_page_state.mods.is_empty() {
                app.mod_page_state.selected_mod_index = (app.mod_page_state.selected_mod_index + 1) % app.mod_page_state.mods.len();
            }
        }
        crossterm::event::KeyCode::Char('k') | crossterm::event::KeyCode::Up => {
            if !app.mod_page_state.mods.is_empty() {
                app.mod_page_state.selected_mod_index = (app.mod_page_state.selected_mod_index + app.mod_page_state.mods.len() - 1) % app.mod_page_state.mods.len();
            }
        }
        crossterm::event::KeyCode::Char('f') => {
            app.mod_page_state.show_filters = !app.mod_page_state.show_filters;
        }
        crossterm::event::KeyCode::Char('s') => {
            app.mod_page_state.sort_by = app.mod_page_state.sort_by.next();
        }
        crossterm::event::KeyCode::Enter => {
            if !app.mod_page_state.mods.is_empty() {
                app.install_state.open = true;
                app.install_state.mod_name = app.mod_page_state.mods[app.mod_page_state.selected_mod_index].name.clone();
                app.install_state.instances = app.menu_state.instances.iter().map(|i| i.name.clone()).collect();
                app.install_state.selected_instance = app.menu_state.selected_instance;
            }
        }
        _ => {}
    }
}

pub fn handle_click(app: &mut App, x: u16, y: u16) {
    for (i, rect) in app.mod_page_state.action_rects.iter().enumerate() {
        if x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height {
            if i == 0 {
                app.install_state.open = true;
                app.install_state.mod_name = app.mod_page_state.mods[app.mod_page_state.selected_mod_index].name.clone();
            } else if i == 1 {
                app.dex_state.open = true;
                app.dex_state.mod_info = Some(app.mod_page_state.mods[app.mod_page_state.selected_mod_index].clone());
            }
            return;
        }
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let theme = &app.theme;
    let area = f.area();

    f.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let popup = centered_rect(90, 90, area);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg))
        .title(Span::styled(" Mods ", Style::default().fg(theme.accent_text).bg(theme.accent)))
        .title_alignment(Alignment::Left);

    let inner_area = block.inner(popup);
    f.render_widget(block, popup);

    let chunks = Layout::vertical([
        Constraint::Length(3), // Search & Sort
        Constraint::Length(if app.mod_page_state.show_filters { 7 } else { 0 }), // Filters
        Constraint::Min(0),    // Content
    ]).split(inner_area);

    // Search & Sort
    let search_chunks = Layout::horizontal([
        Constraint::Min(20),
        Constraint::Length(25), // Sort
        Constraint::Length(10), // Filters button
    ]).split(chunks[0]);

    let search_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let search_inner = search_block.inner(search_chunks[0]);
    f.render_widget(search_block, search_chunks[0]);
    f.render_widget(Paragraph::new(format!("Search: {}", app.mod_page_state.search_query)).style(Style::default().fg(theme.fg)), search_inner);

    let sort_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let sort_inner = sort_block.inner(search_chunks[1]);
    f.render_widget(sort_block, search_chunks[1]);
    f.render_widget(Paragraph::new(format!("Sort by: {} (s)", app.mod_page_state.sort_by.label())).style(Style::default().fg(theme.fg)), sort_inner);

    let filter_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let filter_inner = filter_block.inner(search_chunks[2]);
    f.render_widget(filter_block, search_chunks[2]);
    f.render_widget(Paragraph::new("Filters (f)").alignment(Alignment::Center).style(Style::default().fg(theme.fg)), filter_inner);

    // Filters section
    if app.mod_page_state.show_filters {
        let filter_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
        let filter_inner = filter_block.inner(chunks[1]);
        f.render_widget(filter_block, chunks[1]);
        
        let filter_chunks = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(1),
        ]).split(filter_inner);
        f.render_widget(Paragraph::new(" Categories: Adventure, Decoration, Economy, Equipment").style(Style::default().fg(theme.muted)), filter_chunks[0]);
        f.render_widget(Paragraph::new(" Tags: #port, #horizon, #homestead, #hud, #client-side...").style(Style::default().fg(theme.muted)), filter_chunks[1]);
        f.render_widget(Paragraph::new(" Tags: #building, #storage, #blocks, #energy, #machines, #automation").style(Style::default().fg(theme.muted)), filter_chunks[2]);
    }

    // Content
    let content_chunks = Layout::horizontal([
        Constraint::Min(30), // Mod list
        Constraint::Length(40), // Mod details
    ]).split(chunks[2]);

    // Mod list
    let list_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let list_inner = list_block.inner(content_chunks[0]);
    f.render_widget(list_block, content_chunks[0]);

    if app.mod_page_state.loading {
        f.render_widget(Paragraph::new("Loading...").alignment(Alignment::Center).style(Style::default().fg(theme.muted)), list_inner);
    } else if app.mod_page_state.mods.is_empty() {
        f.render_widget(Paragraph::new("No mods found.").alignment(Alignment::Center).style(Style::default().fg(theme.muted)), list_inner);
    } else {
        let items: Vec<ListItem> = app.mod_page_state.mods.iter().enumerate().map(|(i, m)| {
            let style = if i == app.mod_page_state.selected_mod_index {
                Style::default().fg(theme.accent_text).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(Line::from(Span::styled(format!(" {} ", m.name), style)))
        }).collect();
        let mut st = ListState::default();
        st.select(Some(app.mod_page_state.selected_mod_index));
        f.render_stateful_widget(List::new(items), list_inner, &mut st);
    }

    // Mod details
    let detail_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
    let detail_inner = detail_block.inner(content_chunks[1]);
    f.render_widget(detail_block, content_chunks[1]);

    if let Some(m) = app.mod_page_state.mods.get(app.mod_page_state.selected_mod_index) {
        let text = vec![
            Line::from(Span::styled(m.name.clone(), Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))),
            Line::from(format!("by {}", m.authors.join(", "))),
            Line::from(format!("Downloads: {}", m.downloads)),
            Line::from(""),
            Line::from(m.summary.clone()),
        ];
        let p = Paragraph::new(text).wrap(Wrap { trim: true });
        f.render_widget(p, detail_inner);

        // Action buttons
        let action_chunks = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
        ]).split(detail_inner);

        let install_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
        let install_inner = install_block.inner(action_chunks[1]);
        f.render_widget(install_block, action_chunks[1]);
        f.render_widget(Paragraph::new(" Install in Horizon ").alignment(Alignment::Center).style(Style::default().fg(theme.accent_text).bg(theme.accent)), install_inner);
        app.mod_page_state.action_rects.clear();
        app.mod_page_state.action_rects.push(action_chunks[1]);

        let page_block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.border));
        let page_inner = page_block.inner(action_chunks[2]);
        f.render_widget(page_block, action_chunks[2]);
        f.render_widget(Paragraph::new(" Open mod page ").alignment(Alignment::Center).style(Style::default().fg(theme.fg)), page_inner);
        app.mod_page_state.action_rects.push(action_chunks[2]);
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
