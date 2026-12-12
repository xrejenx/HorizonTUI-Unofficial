use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};
use crate::App;

pub struct DexState {
    pub open: bool,
    pub mod_info: Option<super::modpage::ModEntry>,
}

impl Default for DexState {
    fn default() -> Self {
        Self {
            open: false,
            mod_info: None,
        }
    }
}

pub fn handle_key(app: &mut App, key: crossterm::event::KeyCode) {
    if !app.dex_state.open { return; }
    if key == crossterm::event::KeyCode::Esc {
        app.dex_state.open = false;
        app.screen = crate::AppScreen::ModPage;
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    if !app.dex_state.open { return; }
    let theme = &app.theme;
    let area = f.area();

    let popup = centered_rect(80, 80, area);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.bg))
        .title(Span::styled(" Mod Details ", Style::default().fg(theme.accent_text).bg(theme.accent)))
        .title_alignment(Alignment::Left);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    if let Some(m) = &app.dex_state.mod_info {
        let mut text = vec![
            Line::from(Span::styled(m.name.clone(), Style::default().fg(theme.accent).add_modifier(Modifier::BOLD))),
            Line::from(format!("by {}", m.authors.join(", "))),
            Line::from(format!("Downloads: {}", m.downloads)),
            Line::from(""),
            Line::from(m.summary.clone()),
            Line::from(""),
            Line::from(Span::styled("Description", Style::default().fg(theme.fg).add_modifier(Modifier::BOLD))),
            Line::from("Full description here..."),
        ];
        let p = Paragraph::new(text).wrap(Wrap { trim: true });
        f.render_widget(p, inner);
    } else {
        f.render_widget(Paragraph::new("No mod selected").alignment(Alignment::Center), inner);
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
