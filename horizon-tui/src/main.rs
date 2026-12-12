mod tui;
mod login;

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseEventKind, MouseButton},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, stdout};
use std::time::Duration;

#[derive(PartialEq)]
enum AppScreen {
    Boot,
    Login,
}

struct App {
    screen: AppScreen,
    // State for Boot screen
    boot_progress: f64,
    boot_status: String,
    // State for Login screen
    login_selected: usize,
    login_options: Vec<&'static str>,
    is_logged_in: bool,
    username: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App {
        screen: AppScreen::Boot,
        boot_progress: 0.0,
        boot_status: "Checking TUI update...".to_string(),
        login_selected: 0,
        login_options: vec!["Switch", "Logout", "Continue"],
        is_logged_in: true, // Mock state for demonstration
        username: "User".to_string(),
    };

    // Main loop
    loop {
        terminal.draw(|f| match app.screen {
            AppScreen::Boot => tui::draw(f, &app),
            AppScreen::Login => login::draw(f, &app),
        })?;

        // Handle Events
        if event::poll(Duration::from_millis(50))? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind == KeyEventKind::Press {
                        match key.code {
                            KeyCode::Char('q') => break,
                            KeyCode::Down | KeyCode::Char('j') => {
                                if app.screen == AppScreen::Login {
                                    app.login_selected = (app.login_selected + 1) % app.login_options.len();
                                }
                            }
                            KeyCode::Up | KeyCode::Char('k') => {
                                if app.screen == AppScreen::Login {
                                    app.login_selected = (app.login_selected + app.login_options.len() - 1) % app.login_options.len();
                                }
                            }
                            KeyCode::Enter => {
                                if app.screen == AppScreen::Login {
                                    // Handle selection (mock)
                                    match app.login_options[app.login_selected] {
                                        "Continue" => app.screen = AppScreen::Boot, // Mock transition
                                        "Logout" => {
                                            app.is_logged_in = false;
                                            app.login_options = vec!["Login"];
                                            app.login_selected = 0;
                                        }
                                        "Login" => {
                                            app.is_logged_in = true;
                                            app.username = "NewUser".to_string();
                                            app.login_options = vec!["Switch", "Logout", "Continue"];
                                            app.login_selected = 0;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Event::Mouse(mouse) => {
                    if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                        // Example: Simple hit testing for login screen
                        // In a real app, you'd compute the Rect of the options list and check `contains`.
                        if app.screen == AppScreen::Login {
                            // This is a simplified example. You would calculate the exact Rect of the list.
                            // if list_rect.contains(Position { x: mouse.column, y: mouse.row }) { ... }
                        }
                    }
                }
                _ => {}
            }
        }

        // Mock Boot logic for demonstration
        if app.screen == AppScreen::Boot {
            if app.boot_progress < 100.0 {
                app.boot_progress += 0.5;
                if app.boot_progress > 30.0 && app.boot_progress < 31.0 {
                    app.boot_status = "Checking Horizon Launcher update...".to_string();
                } else if app.boot_progress > 60.0 && app.boot_progress < 61.0 {
                    app.boot_status = "Downloading Launcher update...".to_string();
                } else if app.boot_progress >= 100.0 {
                    app.screen = AppScreen::Login;
                }
            }
        }
    }

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    terminal.show_cursor()?;
    Ok(())
}