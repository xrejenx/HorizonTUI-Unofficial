// src/main.rs
mod login;
mod tui;

use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind,
        MouseButton, MouseEventKind,
    },
    execute,
};
use std::io::stdout;
use std::time::Duration;

#[derive(PartialEq, Clone, Copy)]
pub enum AppScreen {
    Boot,
    Login,
}

pub struct App {
    pub screen: AppScreen,
    pub boot_progress: f64,
    pub boot_status: String,
    pub login_selected: usize,
    pub login_options: Vec<&'static str>,
    pub is_logged_in: bool,
    pub username: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ratatui::init() enables raw mode + alternate screen and installs a panic hook
    let mut terminal = ratatui::init();
    let _ = execute!(stdout(), EnableMouseCapture);

    let mut app = App {
        screen: AppScreen::Boot,
        boot_progress: 0.0,
        boot_status: "Starting…".to_string(),
        login_selected: 0,
        login_options: vec!["Switch", "Logout", "Continue"],
        is_logged_in: true,
        username: "User".to_string(),
    };

    // ── Boot phase: blocks main thread, redraws after every state change ──
    {
        let term = &mut terminal;
        tui::run_updates(&mut app, |a| {
            let _ = term.draw(|f| tui::draw(f, a));
        });
    }
    app.screen = AppScreen::Login;

    // ── Main interactive loop ──
    let res = run_loop(&mut terminal, &mut app);

    // ── Cleanup ──
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    res
}

fn run_loop(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        terminal.draw(|f| match app.screen {
            AppScreen::Boot => tui::draw(f, app),
            AppScreen::Login => login::draw(f, app),
        })?;

        if !event::poll(Duration::from_millis(100))? {
            continue;
        }

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Down | KeyCode::Char('j') => {
                    if app.screen == AppScreen::Login && !app.login_options.is_empty() {
                        app.login_selected =
                            (app.login_selected + 1) % app.login_options.len();
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if app.screen == AppScreen::Login && !app.login_options.is_empty() {
                        app.login_selected = (app.login_selected
                            + app.login_options.len()
                            - 1)
                            % app.login_options.len();
                    }
                }
                KeyCode::Enter => {
                    if app.screen == AppScreen::Login && !app.login_options.is_empty() {
                        handle_login_action(app);
                    }
                }
                _ => {}
            },
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollDown => {
                    if app.screen == AppScreen::Login && !app.login_options.is_empty() {
                        app.login_selected =
                            (app.login_selected + 1) % app.login_options.len();
                    }
                }
                MouseEventKind::ScrollUp => {
                    if app.screen == AppScreen::Login && !app.login_options.is_empty() {
                        app.login_selected = (app.login_selected
                            + app.login_options.len()
                            - 1)
                            % app.login_options.len();
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    // TODO: hit-test the List Rect from login::draw to jump-select on click.
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn handle_login_action(app: &mut App) {
    match app.login_options[app.login_selected] {
        "Continue" => {
            // TODO: transition to main menu screen
        }
        "Switch" => {
            // TODO: run `horizon-launcher account sign-in`
        }
        "Logout" => {
            app.is_logged_in = false;
            app.username.clear();
            app.login_options = vec!["Login"];
            app.login_selected = 0;
        }
        "Login" => {
            app.is_logged_in = true;
            app.username = "User".to_string();
            app.login_options = vec!["Switch", "Logout", "Continue"];
            app.login_selected = 0;
        }
        _ => {}
    }
}