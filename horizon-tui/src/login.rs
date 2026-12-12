// src/login.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use crate::App;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup = centered_rect(40, 25, area);
    f.render_widget(Clear, popup);

    let block = Block::default().borders(Borders::ALL).title(" Login ");
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let chunks = Layout::vertical([
        Constraint::Length(1), // spacer
        Constraint::Length(1), // status
        Constraint::Length(1), // spacer
        Constraint::Min(3),    // options
    ])
    .split(inner);

    // Status line: "Login as \"User\"" or "Not logged in"
    let (status, color) = if app.is_logged_in {
        (format!("Login as \"{}\"", app.username), Color::Green)
    } else {
        ("Not logged in".to_string(), Color::Red)
    };
    f.render_widget(
        Paragraph::new(status)
            .alignment(Alignment::Center)
            .style(Style::default().fg(color)),
        chunks[1],
    );

    // Options list
    let items: Vec<ListItem> = app
        .login_options
        .iter()
        .map(|&opt| ListItem::new(Line::from(Span::raw(opt))))
        .collect();

    let list = List::new(items)
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");

    let mut state = ListState::default();
    state.select(Some(app.login_selected));

    f.render_stateful_widget(list, chunks[3], &mut state);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let v = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(r);
    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(v[1])[1]
}