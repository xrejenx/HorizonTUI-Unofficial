// src/tui.rs
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use std::path::PathBuf;

// ─────────────────────────────────────────────────────────────
// Boot phases
// ─────────────────────────────────────────────────────────────
#[derive(PartialEq, Clone, Copy)]
pub enum BootPhase {
    InstallDeps,
    TuiUpdate,
    LauncherUpdate,
    LauncherLocate,
}

pub struct BootState {
    pub phase: BootPhase,
    pub progress: f64,
    pub status: String,
    pub found_paths: Vec<PathBuf>,
    pub selected_path: usize,
    pub input_mode: bool,
    pub input_buffer: String,
}

impl Default for BootState {
    fn default() -> Self {
        Self {
            phase: BootPhase::InstallDeps,
            progress: 0.0,
            status: "Checking dependencies…".into(),
            found_paths: Vec::new(),
            selected_path: 0,
            input_mode: false,
            input_buffer: String::new(),
        }
    }
}

// ─────────────────────────────────────────────────────────────
// Draw
// ─────────────────────────────────────────────────────────────
pub fn draw(f: &mut Frame, state: &BootState) {
    let area = f.area();
    let popup = centered_rect(60, 24, area);
    f.render_widget(Clear, popup);

    let title = match state.phase {
        BootPhase::InstallDeps => " Installing Dependencies ",
        BootPhase::TuiUpdate => " Updating Horizon TUI ",
        BootPhase::LauncherUpdate => " Updating Horizon Launcher ",
        BootPhase::LauncherLocate => " Horizon Launcher Location ",
    };

    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    match state.phase {
        BootPhase::InstallDeps | BootPhase::TuiUpdate | BootPhase::LauncherUpdate => {
            draw_progress(f, inner, state);
        }
        BootPhase::LauncherLocate => {
            draw_locate(f, inner, state);
        }
    }
}

fn draw_progress(f: &mut Frame, area: Rect, state: &BootState) {
    let chunks = Layout::vertical([
        Constraint::Length(1), // spacer
        Constraint::Length(1), // status
        Constraint::Length(1), // spacer
        Constraint::Length(1), // percentage
        Constraint::Min(0),
    ])
    .split(area);

    let status = Paragraph::new(state.status.clone())
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Yellow));
    f.render_widget(status, chunks[1]);

    let percent = Paragraph::new(format!("{:.0}%", state.progress))
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD));
    f.render_widget(percent, chunks[3]);
}

fn draw_locate(f: &mut Frame, area: Rect, state: &BootState) {
    let chunks = Layout::vertical([
        Constraint::Length(1), // spacer
        Constraint::Length(1), // status
        Constraint::Length(1), // spacer
        Constraint::Min(5),    // list or input
        Constraint::Length(1), // spacer
        Constraint::Length(1), // buttons
    ])
    .split(area);

    let status_text = if state.input_mode {
        "Enter path to horizon-launcher"
    } else {
        "Found launcher(s)"
    };
    f.render_widget(
        Paragraph::new(status_text).alignment(Alignment::Center),
        chunks[1],
    );

    if state.input_mode {
        let input_block = Block::default().borders(Borders::ALL);
        let input_inner = input_block.inner(chunks[3]);
        f.render_widget(input_block, chunks[3]);
        f.render_widget(
            Paragraph::new(state.input_buffer.clone())
                .style(Style::default().fg(Color::White)),
            input_inner,
        );
    } else {
        let items: Vec<ListItem> = state
            .found_paths
            .iter()
            .map(|p| ListItem::new(p.to_string_lossy().to_string()))
            .collect();
        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol(">> ");
        let mut list_state = ListState::default();
        if !state.found_paths.is_empty() {
            list_state.select(Some(state.selected_path));
        }
        f.render_stateful_widget(list, chunks[3], &mut list_state);
    }

    let button_text = if state.input_mode {
        "[Done]"
    } else {
        "[Browse]  [Cancel]"
    };
    f.render_widget(
        Paragraph::new(button_text).alignment(Alignment::Center),
        chunks[5],
    );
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