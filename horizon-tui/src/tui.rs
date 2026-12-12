use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    widgets::{Block, Borders, Clear, Gauge, Paragraph},
    Frame,
};
use crate::App;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    
    // 1. Calculate centered popup area (50% width, 30% height)
    let popup_area = centered_rect(50, 30, area);
    
    // 2. Clear background before drawing popup
    f.render_widget(Clear, popup_area);

    // 3. Draw the main Block
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Updating Horizon ");
    let inner_area = block.inner(popup_area);
    f.render_widget(block, popup_area);

    // 4. Split inner area into vertical chunks for status and progress bar
    let chunks = Layout::vertical([
        Constraint::Length(1), // Spacer
        Constraint::Length(1), // Status Text
        Constraint::Length(1), // Spacer
        Constraint::Length(3), // Progress Bar
        Constraint::Min(0),    // Rest
    ])
    .split(inner_area);

    // 5. Render Status Text
    let status_paragraph = Paragraph::new(app.boot_status.clone())
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Yellow));
    f.render_widget(status_paragraph, chunks[1]);

    // 6. Render Progress Bar (Gauge)
    let progress_ratio = app.boot_progress / 100.0;
    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::NONE))
        .gauge_style(Style::default().fg(Color::Green))
        .ratio(progress_ratio)
        .label(format!("{:.0}%", app.boot_progress));
    f.render_widget(gauge, chunks[3]);
}

/// Helper function to create a centered rectangle
fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::vertical([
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
    .split(popup_layout[1])[1]
}