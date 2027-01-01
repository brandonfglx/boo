use anyhow::Result;
use chrono::Timelike;
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal, backend::CrosstermBackend, layout::{Alignment, Constraint, Layout, Margin, Rect}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{
        Block, Borders, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap,
        canvas::{Canvas, Circle, Line as CanvasLine},
    },
};
use std::io::{Stdout, stdout};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::{config::BooDirs, convert, todo::TodoStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Convert,
    Clock,
    Todo,
    Stub,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolItem {
    pub title: &'static str,
    pub desc: &'static str,
    pub kind: ToolKind,
}

pub const TOOLS: &[ToolItem] = &[
    ToolItem {
        title: "Convert",
        desc: "Simple file conversions using ffmpeg",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Script",
        desc: "Built-in text editor with a terminal on the side",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Soundbox",
        desc: "Create sounds using the keyboard",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Visualizer",
        desc: "Create a waveform video from any .wav file",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "toASCII",
        desc: "Convert any photo or video into ASCII art",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Crush",
        desc: "Sound manipulator geared to bit crushing",
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Clock",
        desc: "An animated clock app",
        kind: ToolKind::Clock,
    },
    ToolItem {
        title: "Todo",
        desc: "A plain todo app",
        kind: ToolKind::Todo,
    },
    ToolItem {
        title: "Player",
        desc: "Play any sound or video file rendered inside the TUI",
        kind: ToolKind::Stub,
    },
];

pub fn index_of(title: &str) -> Option<usize> {
    TOOLS.iter().position(|t| t.title == title)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConvertField {
    Input,
    To,
    Output,
    Overwrite,
}

enum ConvertMsg {
    Progress(u8),
    Done(Result<PathBuf, String>),
}

struct ConvertState {
    input: String,
    to: String,
    output: String,
    overwrite: bool,
    focus: ConvertField,
    status: String,
    progress: u8,
    rx: Option<Receiver<ConvertMsg>>,
}

impl ConvertState {
    fn new() -> Self {
        Self {
            input: String::new(),
            to: String::new(),
            output: String::new(),
            overwrite: false,
            focus: ConvertField::Input,
            status: "[tab] navigate | [enter] convert".to_string(),
            progress: 0,
            rx: None,
        }
    }

    fn focused_text_mut(&mut self) -> Option<&mut String> {
        match self.focus {
            ConvertField::Input => Some(&mut self.input),
            ConvertField::To => Some(&mut self.to),
            ConvertField::Output => Some(&mut self.output),
            ConvertField::Overwrite => None,
        }
    }

    fn cycle_field(&mut self, forward: bool) {
        self.focus = match (self.focus, forward) {
            (ConvertField::Input, true) => ConvertField::To,
            (ConvertField::To, true) => ConvertField::Output,
            (ConvertField::Output, true) => ConvertField::Overwrite,
            (ConvertField::Overwrite, true) => ConvertField::Input,
            (ConvertField::Input, false) => ConvertField::Overwrite,
            (ConvertField::To, false) => ConvertField::Input,
            (ConvertField::Output, false) => ConvertField::To,
            (ConvertField::Overwrite, false) => ConvertField::Output,
        };
    }

    fn toggle_overwrite(&mut self) {
        self.overwrite = !self.overwrite;
    }

    fn poll(&mut self) {
        let mut finished = false;
        let mut status_update: Option<String> = None;

        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(ConvertMsg::Progress(pct)) => self.progress = pct,
                    Ok(ConvertMsg::Done(Ok(path))) => {
                        self.progress = 100;
                        finished = true;
                        status_update = Some(format!("Done: {}", path.display()));
                        break;
                    }
                    Ok(ConvertMsg::Done(Err(err))) => {
                        finished = true;
                        status_update = Some(format!("Error: {}", err));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }

        if let Some(status) = status_update {
            self.status = status;
        }

        if finished {
            self.rx = None;
        }
    }

    fn start(&mut self) {
        if self.rx.is_some() {
            return;
        }

        let input_text = self.input.trim().to_string();
        if input_text.is_empty() {
            self.status = "Input path is empty".to_string();
            return;
        }

        let to_text = self.to.trim().to_string();
        let to = if to_text.is_empty() {
            None
        } else {
            Some(to_text)
        };

        let out_text = self.output.trim().to_string();
        let output = if out_text.is_empty() {
            None
        } else {
            Some(PathBuf::from(out_text))
        };

        let overwrite = self.overwrite;

        let (tx, rx) = channel::<ConvertMsg>();
        self.rx = Some(rx);
        self.progress = 0;
        self.status = "Converting...".to_string();

        std::thread::spawn(move || {
            let prep = match convert::prepare(
                PathBuf::from(&input_text),
                to,
                None,
                output,
                overwrite,
                Vec::new(),
            ) {
                Ok(p) => p,
                Err(err) => {
                    let _ = tx.send(ConvertMsg::Done(Err(format!("{err:#}"))));
                    return;
                }
            };
            let progress_tx = tx.clone();
            let result = convert::run(&prep, &mut |pct| {
                let _ = progress_tx.send(ConvertMsg::Progress(pct));
            });
            let _ = tx.send(ConvertMsg::Done(result.map_err(|err| format!("{err:#}"))));
        });
    }
}

struct TodoState {
    store: TodoStore,
    list: ListState,
    input: String,
    adding: bool,
    error: String,
}

impl TodoState {
    fn new() -> Result<Self> {
        let dirs = BooDirs::discover()?;
        let store = TodoStore::load(dirs.todo_json())?;
        let mut list = ListState::default();
        if !store.is_empty() {
            list.select(Some(0));
        }

        Ok(Self {
            store,
            list,
            input: String::new(),
            adding: false,
            error: String::new(),
        })
    }

    fn selected_index(&self) -> Option<usize> {
        self.list
            .selected()
            .filter(|&i| i < self.store.items().len())
    }

    fn selected_id(&self) -> Option<u64> {
        self.selected_index().map(|i| self.store.items()[i].id)
    }

    fn clamp_selection(&mut self) {
        if self.store.items().is_empty() {
            self.list.select(None);
        } else {
            let i = self
                .list
                .selected()
                .unwrap_or(0)
                .min(self.store.items().len() - 1);
            self.list.select(Some(i));
        }
    }

    fn move_up(&mut self) {
        let i = self.list.selected().unwrap_or(0);
        self.list.select(Some(i.saturating_sub(1)));
    }

    fn move_down(&mut self) {
        if self.store.items().is_empty() {
            return;
        }

        let i = (self.list.selected().unwrap_or(0) + 1).min(self.store.items().len() - 1);
        self.list.select(Some(i));
    }

    fn save(&mut self) {
        match self.store.save() {
            Ok(()) => self.error.clear(),
            Err(err) => self.error = format!("{err:#}"),
        }
    }

    fn toggle_selected(&mut self) {
        if let Some(id) = self.selected_id()
            && self.store.toggle(id)
        {
            self.save();
        }
    }

    fn remove_selected(&mut self) {
        if let Some(id) = self.selected_id()
            && self.store.remove(id)
        {
            self.save();
            self.clamp_selection();
        }
    }

    fn submit_input(&mut self) {
        let text = std::mem::take(&mut self.input);
        self.adding = false;

        if self.store.add(&text).is_some() {
            self.save();
            let last = self.store.items().len() - 1;
            self.list.select(Some(last));
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Screen {
    Launcher,
    Convert,
    Todo,
    Clock,
    Stub(usize),
}

struct App {
    screen: Screen,
    state: ListState,
    should_quit: bool,
    convert: ConvertState,
    todo: TodoState,
    clock_analog: bool,
}

impl App {
    fn new(init: Option<usize>) -> Result<Self> {
        let selected = init.unwrap_or(0).min(TOOLS.len() - 1);
        let mut state = ListState::default();
        state.select(Some(selected));

        let screen = match init {
            Some(index) => match TOOLS[index].kind {
                ToolKind::Convert => Screen::Convert,
                ToolKind::Todo => Screen::Todo,
                ToolKind::Clock => Screen::Clock,
                ToolKind::Stub => Screen::Stub(index),
            },
            None => Screen::Launcher,
        };

        Ok(Self {
            screen,
            state,
            should_quit: false,
            convert: ConvertState::new(),
            todo: TodoState::new()?,
            clock_analog: true,
        })
    }

    fn selected(&self) -> usize {
        self.state.selected().unwrap_or(0)
    }

    fn move_up(&mut self) {
        self.state.select(Some(self.selected().saturating_sub(1)));
    }

    fn move_down(&mut self) {
        self.state
            .select(Some((self.selected() + 1).min(TOOLS.len() - 1)));
    }

    fn open_selected(&mut self) {
        self.screen = match TOOLS[self.selected()].kind {
            ToolKind::Convert => Screen::Convert,
            ToolKind::Todo => Screen::Todo,
            ToolKind::Clock => Screen::Clock,
            ToolKind::Stub => Screen::Stub(self.selected()),
        };
    }

    fn on_convert_key(&mut self, key: KeyEvent) {
        if self.convert.rx.is_some() {
            if key.code == KeyCode::Esc {
                self.screen = Screen::Launcher;
            }

            return;
        }

        match key.code {
            KeyCode::Esc => self.screen = Screen::Launcher,
            KeyCode::Tab => self.convert.cycle_field(true),
            KeyCode::BackTab => self.convert.cycle_field(false),
            KeyCode::Enter => self.convert.start(),
            KeyCode::Backspace => {
                if let Some(text) = self.convert.focused_text_mut() {
                    text.pop();
                }
            }
            KeyCode::Char(' ') if self.convert.focus == ConvertField::Overwrite => {
                self.convert.toggle_overwrite();
            }
            KeyCode::Char(c) => {
                if self.convert.focus == ConvertField::Overwrite && (c == 'y' || c == 'Y') {
                    self.convert.toggle_overwrite();
                } else if let Some(text) = self.convert.focused_text_mut() {
                    text.push(c);
                }
            }
            _ => {}
        }
    }

    fn on_todo_key(&mut self, key: KeyEvent) {
        if self.todo.adding {
            match key.code {
                KeyCode::Esc => {
                    self.todo.adding = false;
                    self.todo.input.clear();
                }
                KeyCode::Enter => self.todo.submit_input(),
                KeyCode::Backspace | KeyCode::Delete => {
                    self.todo.input.pop();
                }
                KeyCode::Char(c) => self.todo.input.push(c),
                _ => {}
            }

            return;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.screen = Screen::Launcher,
            KeyCode::Up | KeyCode::Char('k') => self.todo.move_up(),
            KeyCode::Down | KeyCode::Char('j') => self.todo.move_down(),
            KeyCode::Char(' ') => self.todo.toggle_selected(),
            KeyCode::Char('d') => self.todo.remove_selected(),
            KeyCode::Char('a') => {
                self.todo.adding = false;
                self.todo.input.clear();
            }
            _ => {}
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match self.screen {
            Screen::Launcher => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
                KeyCode::Up | KeyCode::Char('k') => self.move_up(),
                KeyCode::Down | KeyCode::Char('j') => self.move_down(),
                KeyCode::Enter => self.open_selected(),
                _ => {}
            },
            Screen::Convert => self.on_convert_key(key),
            Screen::Todo => self.on_todo_key(key),
            Screen::Clock => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.screen = Screen::Launcher,
                KeyCode::Tab => self.clock_analog = !self.clock_analog,
                _ => {}
            },
            Screen::Stub(_) => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.screen = Screen::Launcher,
                _ => {}
            },
        }
    }
}

fn install_panic_hook() {
    let orig = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut out = stdout();
        let _ = execute!(out, LeaveAlternateScreen);

        orig(info);
    }));
}

pub fn run(init: Option<usize>) -> Result<()> {
    install_panic_hook();
    enable_raw_mode()?;

    let mut out = stdout();
    execute!(out, EnterAlternateScreen)?;

    let backend = CrosstermBackend::new(out);
    let mut terminal = Terminal::new(backend)?;
    let result = run_app(&mut terminal, init);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<Stdout>>, init: Option<usize>) -> Result<()> {
    let mut app = App::new(init)?;

    while !app.should_quit {
        app.convert.poll();
        terminal.draw(|frame| draw(frame, &mut app))?;

        // Render at 125 fps (around target of 120 fps)
        if event::poll(Duration::from_millis(8))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.on_key(key);
        }
    }

    Ok(())
}

fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);

    let header = Paragraph::new(Line::from(Span::styled(
        "boo",
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title("A One-Stop Shop for Developers"),
    )
    .alignment(Alignment::Center);
    frame.render_widget(header, chunks[0]);

    match app.screen {
        Screen::Launcher => draw_launcher(frame, app, chunks[1]),
        Screen::Convert => draw_convert(frame, &mut app.convert, chunks[1]),
        Screen::Todo => draw_todo(frame, &mut app.todo, chunks[1]),
        Screen::Clock => draw_clock(frame, chunks[1], app.clock_analog),
        Screen::Stub(index) => draw_stub(frame, &TOOLS[index], chunks[1]),
    }

    let footer = match app.screen {
        Screen::Launcher => "[up/down | j/k] navigate | [enter] open | [ctrl+c | q] quit",
        Screen::Convert => {
            "[tab] field | [space] toggle overwrite | [enter] convert | [esc] back | [ctrl+c] quit"
        }
        Screen::Todo if app.todo.adding => "[enter] save | [esc] cancel | [ctrl+c] quit",
        Screen::Todo => {
            "[up/down | j/k] move | [space] done | [a] add | [d] delete | [esc | q] back"
        }
        Screen::Clock => "[tab] toggle mode | [esc | q] back | [ctrl+c] quit",
        _ => "[esc | q] return to launcher | [ctrl+c] quit",
    };
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn draw_launcher(frame: &mut Frame, app: &mut App, area: Rect) {
    let cols =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).split(area);

    let items: Vec<ListItem> = TOOLS.iter().map(|tool| ListItem::new(tool.title)).collect();
    let list = List::new(items)
        .block(Block::default().title("Toolbox").borders(Borders::ALL))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(list, cols[0], &mut app.state);

    let item = &TOOLS[app.selected()];
    let about = Paragraph::new(item.desc)
        .block(Block::default().title("About").borders(Borders::ALL))
        .wrap(Wrap { trim: true });
    frame.render_widget(about, cols[1]);
}

fn field_widget<'a>(title: &'a str, text: &str, focused: bool) -> Paragraph<'a> {
    let display = if focused {
        format!("{text}\u{25588}")
    } else {
        text.to_string()
    };
    Paragraph::new(display).block(Block::default().title(title).borders(Borders::ALL))
}

fn draw_convert(frame: &mut Frame, state: &mut ConvertState, area: Rect) {
    let rows = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Min(0),
    ])
    .split(area);

    frame.render_widget(
        field_widget(
            "Input file",
            &state.input,
            state.focus == ConvertField::Input,
        ),
        rows[0],
    );
    frame.render_widget(
        field_widget(
            "Target extension",
            &state.to,
            state.focus == ConvertField::To,
        ),
        rows[1],
    );
    frame.render_widget(
        field_widget(
            "Output file",
            &state.output,
            state.focus == ConvertField::Output,
        ),
        rows[2],
    );

    let row =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).split(rows[3]);
    let marker = if state.overwrite { "[x]" } else { "[ ]" };

    frame.render_widget(
        Paragraph::new(format!("{} overwrite", marker))
            .block(Block::default().title("Options").borders(Borders::ALL)),
        row[0],
    );
    frame.render_widget(
        Gauge::default()
            .percent(u16::from(state.progress))
            .label(format!("{}%", state.progress))
            .gauge_style(Style::default().fg(Color::Cyan))
            .block(Block::default().title("Progress").borders(Borders::ALL)),
        row[1],
    );
    frame.render_widget(
        Paragraph::new(state.status.clone())
            .block(Block::default().title("Status").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        rows[4],
    );
}

fn draw_todo(frame: &mut Frame, state: &mut TodoState, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).split(area);

    let items: Vec<ListItem> = state
        .store
        .items()
        .iter()
        .map(|item| {
            let mark = if item.done { "[x]" } else { "[ ]" };
            let style = if item.done {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default()
            };

            ListItem::new(Line::from(Span::styled(
                format!("{} {}", mark, item.text),
                style,
            )))
        })
        .collect();

    let list = List::new(items)
        .block(Block::default().title("Todo").borders(Borders::ALL))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(list, rows[0], &mut state.list);

    let bottom = if state.adding {
        Paragraph::new(format!("{}\u{2588}", state.input))
            .block(Block::default().title("New Todo").borders(Borders::ALL))
    } else if !state.error.is_empty() {
        Paragraph::new(Span::styled(
            state.error.clone(),
            Style::default().fg(Color::Red),
        ))
        .block(Block::default().title("Error").borders(Borders::ALL))
    } else {
        Paragraph::new("No todos").block(Block::default().title("Todo").borders(Borders::ALL))
    };
    frame.render_widget(bottom, rows[1]);
}

fn hand_endpoint(angle_deg: f64, length: f64) -> (f64, f64) {
    let rad = angle_deg.to_radians();
    (length * rad.sin(), length * rad.cos())
}

const DIGIT_GLYPHS: [[&str; 5]; 10] = [
	[" █ ", "█ █", "█ █", "█ █", " █ "],
    [" █ ", "██ ", " █ ", " █ ", "███"],
    ["███", "  █", "███", "█  ", "███"],
    ["███", "  █", " ██", "  █", "███"],
    ["█ █", "█ █", "███", "  █", "  █"], 
    ["███", "█  ", "███", "  █", "███"], 
    ["███", "█  ", "███", "█ █", "███"],
    ["███", "  █", "  █", " █ ", " █ "],
    ["███", "█ █", "███", "█ █", "███"],
    ["███", "█ █", "███", "  █", "███"],
];

const COLON_GLYPH: [&str; 5] = ["   ", " █ ", "   ", " █ ", "   "];

fn render_large_time(time: &str, double: bool) -> Vec<String> {
	let mut lines = Vec::with_capacity(5);

	for row in 0..5 {
		let mut line = String::new();
		for ch in time.chars() {
			let glyph: &str = match ch {
				'0'..='9' => DIGIT_GLYPHS[(ch as usize) - ('0' as usize)][row],
				':' => COLON_GLYPH[row],
				_ => "   ",
			};

			for pixel in glyph.chars() {
				if pixel == '█' {
					if double {
						line.push_str("██");
					} else {
						line.push('█');
					}
				} else if double {
					line.push_str("  ");
				} else {
					line.push(' ');
				}
			}

			if double {
				line.push_str("  ");
			} else {
				line.push(' ');
			}
		}

		lines.push(line);
	}

	lines
}

fn centered_square(area: Rect) -> Rect {
	let mut width = area.width;
	let mut height = width / 2;

	if height > area.height {
		height = area.height;
		width = height.saturating_mul(2);
	}

	Rect {
		x: area.x + area.width.saturating_sub(width) / 2,
		y: area.y + area.height.saturating_sub(height) / 2,
		width,
		height
	}
}

// Compensate for difference between terminal text height and monospace width
const CLOCK_Y_STRETCH: f64 = 1.12;

fn draw_clock(frame: &mut Frame, area: Rect, analog: bool) {
	frame.render_widget(Block::default().title("Clock").borders(Borders::ALL), area);

	let inner = area.inner(Margin::new(1, 1));
	if inner.width < 2 || inner.height == 0 {
		return;
	}

    if analog {
        let now = chrono::Local::now();
        let sec = now.second() as f64 + f64::from(now.nanosecond()) / 1_000_000_000.0;
        let min = now.minute() as f64 + sec / 60.0;
        let hour = f64::from(now.hour() % 12) + min / 60.0;
        let (hx, hy) = hand_endpoint(hour * 30.0, 0.55);
        let (mx, my) = hand_endpoint(min * 6.0, 0.8);
        let (sx, sy) = hand_endpoint(sec * 6.0, 0.92);

        let canvas = Canvas::default()
            .x_bounds([-1.15, 1.15])
            .y_bounds([-1.15 * CLOCK_Y_STRETCH, 1.15 * CLOCK_Y_STRETCH])
            .paint(move |ctx| {
                ctx.draw(&Circle::new(0.0, 0.0, 1.0, Color::Gray));

                for tick in 0..12 {
                    let angle = f64::from(tick) * 30.0;
                    let (x1, y1) = hand_endpoint(angle, 0.86);
                    let (x2, y2) = hand_endpoint(angle, 1.0);
                    ctx.draw(&CanvasLine::new(x1, y1, x2, y2, Color::DarkGray));
                }

                ctx.draw(&CanvasLine::new(0.0, 0.0, hx, hy, Color::White));
                ctx.draw(&CanvasLine::new(0.0, 0.0, mx, my, Color::White));
                ctx.draw(&CanvasLine::new(0.0, 0.0, sx, sy, Color::Red));
                ctx.draw(&Circle::new(0.0, 0.0, 0.035, Color::White));
            });

        frame.render_widget(canvas, centered_square(inner));
        return;
    }

    let now = chrono::Local::now();
    let rows = Layout::vertical([
		Constraint::Fill(1),
		Constraint::Length(1),
		Constraint::Length(1),
		Constraint::Length(5),
		Constraint::Fill(1),
	]).split(inner);

	let date = Paragraph::new(now.format("%A, %d %B, %Y").to_string()).style(Style::default().fg(Color::Gray)).alignment(Alignment::Center);
	frame.render_widget(date, rows[1]);

	let double = inner.width >= 66;
	let lines: Vec<Line> = render_large_time(&now.format("%H:%M:%S").to_string(), double).iter().map(|line| Line::from(Span::styled(line.clone(), Style::default().fg(Color::DarkGray).add_modifier(Modifier::BOLD)))).collect();
	let time = Paragraph::new(lines).alignment(Alignment::Center);

	frame.render_widget(time, rows[3]);
}

fn draw_stub(frame: &mut Frame, item: &ToolItem, area: ratatui::layout::Rect) {
    frame.render_widget(Clear, area);

    let text = format!("{}: Currently Unavailable", item.title);

    let stub = Paragraph::new(text)
        .block(
            Block::default()
                .title(item.title.to_string())
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: true });
    frame.render_widget(stub, area);
}
