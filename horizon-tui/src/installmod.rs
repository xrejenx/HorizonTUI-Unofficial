use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::Span,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use crate::App;

pub struct InstallState {
    pub open: bool,
    pub mod_name: String,
    pub instances: Vec<String>,
    pub selected_instance: usize,
    pub installing: bool,
}

impl Default for InstallState {
    fn default() -> Self {
        Self {
            open: false,
            mod_name: String::new(),
            instances: Vec::new(),
            selected_instance: 0,
            installing: false,
        }
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    if !app.install_state.open { return; }
    let theme = &app.theme;
    let area = f.area();

    let popup = centered_rect(60, 20, area);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .title(Span::styled(" Install Mod ", Style::default().fg(theme.accent_text).bg(theme.accent)))
        .title_alignment(Alignment::Left);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let chunks = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ]).split(inner);

    f.render_widget(Paragraph::new(format!("Install '{}' to:", app.install_state.mod_name)).alignment(Alignment::Center).style(Style::default().fg(theme.fg)), chunks[1]);

    let items: Vec<ListItem> = app.install_state.instances.iter().enumerate().map(|(i, inst)| {
        let style = if i == app.install_state.selected_instance {
            Style::default().fg(theme.accent_text).bg(theme.accent)
        } else {
            Style::default().fg(theme.fg)
        };
        ListItem::new(ratatui::text::Line::from(Span::styled(format!(" {} ", inst), style)))
    }).collect();
    let mut st = ListState::default();
    st.select(Some(app.install_state.selected_instance));
    f.render_stateful_widget(List::new(items), chunks[2], &mut st);

    f.render_widget(Paragraph::new("Enter to install, Esc to cancel").alignment(Alignment::Center).style(Style::default().fg(theme.muted)), chunks[3]);
}

pub fn handle_key(app: &mut App, key: crossterm::event::KeyCode) {
    if !app.install_state.open { return; }
    match key {
        crossterm::event::KeyCode::Esc => {
            app.install_state.open = false;
        }
        crossterm::event::KeyCode::Char('j') | crossterm::event::KeyCode::Down => {
            if !app.install_state.instances.is_empty() {
                app.install_state.selected_instance = (app.install_state.selected_instance + 1) % app.install_state.instances.len();
            }
        }
        crossterm::event::KeyCode::Char('k') | crossterm::event::KeyCode::Up => {
            if !app.install_state.instances.is_empty() {
                app.install_state.selected_instance = (app.install_state.selected_instance + app.install_state.instances.len() - 1) % app.install_state.instances.len();
            }
        }
        crossterm::event::KeyCode::Enter => {
            app.install_state.open = false;
            if let Some(launcher) = app.launcher_path.clone() {
                if let Some(inst) = app.install_state.instances.get(app.install_state.selected_instance) {
                    let mod_name = app.install_state.mod_name.clone();
                    let _ = std::process::Command::new(launcher)
                        .args(["mods", "install", &mod_name, "--source", "horizon", "--instance", inst])
                        .spawn();
                }
            }
        }
        _ => {}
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
