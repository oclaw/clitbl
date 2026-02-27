use std::fs::OpenOptions;
use std::io::{self, BufRead, Write};

use arboard::Clipboard;
use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    terminal::{disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Terminal, TerminalOptions, Viewport,
    backend::CrosstermBackend,
    layout::Constraint,
    style::{Modifier, Style},
    widgets::{Cell, Row, Table},
};

// Split a line into columns on whitespace, treating everything from the
// MAX_SPLITS-th token onward as a single tail column so that paths / messages
// with internal spaces stay intact.
const MAX_SPLITS: usize = 15;

fn split_columns(line: &str) -> Vec<String> {
    let mut cols: Vec<String> = Vec::new();
    let mut remaining = line.trim();

    loop {
        remaining = remaining.trim_start();
        if remaining.is_empty() {
            break;
        }
        if cols.len() == MAX_SPLITS {
            cols.push(remaining.to_string());
            break;
        }
        let end = remaining
            .find(|c: char| c.is_whitespace())
            .unwrap_or(remaining.len());
        cols.push(remaining[..end].to_string());
        remaining = &remaining[end..];
    }

    cols
}

struct AppState {
    rows: Vec<Vec<String>>,
    original_lines: Vec<String>,
    row: usize,
    col: usize,
}

impl AppState {
    fn new(rows: Vec<Vec<String>>, original_lines: Vec<String>) -> Self {
        Self { rows, original_lines, row: 0, col: 0 }
    }

    fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            self.clamp_col();
        }
    }

    fn move_down(&mut self) {
        if self.row + 1 < self.rows.len() {
            self.row += 1;
            self.clamp_col();
        }
    }

    fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        }
    }

    fn move_right(&mut self) {
        let max = self.current_row_cols().saturating_sub(1);
        if self.col < max {
            self.col += 1;
        }
    }

    fn clamp_col(&mut self) {
        let max = self.current_row_cols().saturating_sub(1);
        if self.col > max {
            self.col = max;
        }
    }

    fn current_row_cols(&self) -> usize {
        self.rows.get(self.row).map(|r| r.len()).unwrap_or(0)
    }

    fn selected_cell(&self) -> Option<&str> {
        self.rows.get(self.row)?.get(self.col).map(String::as_str)
    }

    fn selected_line(&self) -> Option<&str> {
        self.original_lines.get(self.row).map(String::as_str)
    }
}

fn main() -> io::Result<()> {
    // Collect all piped lines before touching the terminal.
    let stdin = io::stdin();
    let (raw_rows, original_lines): (Vec<Vec<String>>, Vec<String>) = stdin
        .lock()
        .lines()
        .filter_map(|l| l.ok())
        .filter_map(|l| {
            let cols = split_columns(&l);
            if cols.is_empty() { None } else { Some((cols, l)) }
        })
        .unzip();

    if raw_rows.is_empty() {
        return Ok(());
    }

    // Open /dev/tty for TUI output and keyboard input (stdin is the pipe).
    let tty_out = OpenOptions::new().read(true).write(true).open("/dev/tty")?;

    enable_raw_mode()?;

    let term_height = crossterm::terminal::size()
        .map(|(_, h)| h.saturating_sub(1))
        .unwrap_or(24);
    let viewport_height = (raw_rows.len() as u16).min(term_height) as usize;

    let backend = CrosstermBackend::new(tty_out);
    let mut terminal = Terminal::with_options(
        backend,
        TerminalOptions {
            viewport: Viewport::Inline(viewport_height as u16),
        },
    )?;

    let mut state = AppState::new(raw_rows, original_lines);
    let mut scroll_offset: usize = 0;

    let output = run_loop(
        &mut terminal,
        &mut state,
        &mut scroll_offset,
        viewport_height,
    );

    disable_raw_mode()?;
    writeln!(terminal.backend_mut())?;

    if let Some(text) = output? {
        println!("{}", text);
    }
    Ok(())
}

// Compute the display width of each column as the max char-count across all
// rows for that column index. Stable for the lifetime of the session so
// columns don't shift width as the user scrolls.
fn compute_col_widths(rows: &[Vec<String>]) -> Vec<u16> {
    let max_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    (0..max_cols)
        .map(|col_idx| {
            rows.iter()
                .filter_map(|row| row.get(col_idx))
                .map(|cell| cell.chars().count() as u16)
                .max()
                .unwrap_or(1)
        })
        .collect()
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::fs::File>>,
    state: &mut AppState,
    scroll_offset: &mut usize,
    viewport_height: usize,
) -> io::Result<Option<String>> {
    let col_widths = compute_col_widths(&state.rows);

    loop {
        // Keep selected row within the visible window.
        if state.row < *scroll_offset {
            *scroll_offset = state.row;
        } else if state.row >= *scroll_offset + viewport_height {
            *scroll_offset = state.row - viewport_height + 1;
        }

        let visible: Vec<&Vec<String>> = state
            .rows
            .iter()
            .skip(*scroll_offset)
            .take(viewport_height)
            .collect();

        let sel_row = state.row;
        let sel_col = state.col;
        let offset = *scroll_offset;

        terminal.draw(|frame| {
            let area = frame.area();

            let rows: Vec<Row> = visible
                .iter()
                .enumerate()
                .map(|(view_idx, cols)| {
                    let abs_row = view_idx + offset;
                    let is_sel_row = abs_row == sel_row;

                    let cells: Vec<Cell> = cols
                        .iter()
                        .enumerate()
                        .map(|(col_idx, text)| {
                            if is_sel_row && col_idx == sel_col {
                                Cell::from(text.as_str())
                                    .style(Style::default().add_modifier(Modifier::REVERSED))
                            } else {
                                Cell::from(text.as_str())
                            }
                        })
                        .collect();

                    Row::new(cells)
                })
                .collect();

            let constraints: Vec<Constraint> = col_widths
                .iter()
                .map(|&w| Constraint::Length(w))
                .collect();

            // Render without using TableState row-level highlighting since we
            // do per-cell highlighting ourselves above.
            frame.render_widget(Table::new(rows, constraints), area);
        })?;

        if let Event::Key(key) = event::read()? {
            match (key.code, key.modifiers) {
                (KeyCode::Up, _) => state.move_up(),
                (KeyCode::Down, _) => state.move_down(),
                (KeyCode::Left, _) => state.move_left(),
                (KeyCode::Right, _) => state.move_right(),
                (KeyCode::Enter, _) => {
                    if let Some(text) = state.selected_cell() {
                        let text = text.to_string();
                        let _ = Clipboard::new().and_then(|mut cb| cb.set_text(text));
                    }
                    break;
                }
                (KeyCode::Char('q'), _) | (KeyCode::Char('c'), KeyModifiers::CONTROL) => break,
                (KeyCode::Esc, _) => {
                    return Ok(state.selected_line().map(str::to_string));
                }
                _ => {}
            }
        }
    }

    Ok(None)
}
