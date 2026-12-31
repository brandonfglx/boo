use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};
use std::io::{Stdout, stdout};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Clock,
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
        kind: ToolKind::Stub,
    },
    ToolItem {
        title: "Todo",
        desc: "A plain todo app",
        kind: ToolKind::Stub,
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

#[derive(Debug, Clone, Copy)]
enum Screen {
    Launcher,
    Clock,
    Stub(usize),
}

struct App {
    screen: Screen,
    state: ListState,
    should_quit: bool,
}

impl App {
    fn new(init: Option<usize>) -> Self {
        let selected = init.unwrap_or(0).min(TOOLS.len() - 1);
        let mut state = ListState::default();
        state.select(Some(selected));

        let screen = match init {
            Some(index) if TOOLS[index].kind == ToolKind::Clock => Screen::Clock,
            Some(index) => Screen::Stub(index),
            None => Screen::Launcher,
        };

        Self {
            screen,
            state,
            should_quit: false,
        }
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
            ToolKind::Clock => Screen::Clock,
            ToolKind::Stub => Screen::Stub(self.selected()),
        };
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
            _ => match key.code {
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
    let mut app = App::new(init);

    while !app.should_quit {
        terminal.draw(|frame| draw(frame, &mut app))?;

        // Render at 125 fps (around target of 120 fps)
        if event::poll(Duration::from_millis(8))?
            && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press {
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
        Screen::Clock => draw_clock(frame, chunks[1]),
        Screen::Stub(index) => draw_stub(frame, &TOOLS[index], chunks[1]),
    }

    let footer = match app.screen {
        Screen::Launcher => "[up/down | j/k] navigate | [enter] open | [ctrl+c | q] quit",
        _ => "[esc | q] return to launcher | [ctrl+c] quit",
    };
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn draw_launcher(frame: &mut Frame, app: &mut App, area: ratatui::layout::Rect) {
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
    let status = match item.kind {
        ToolKind::Clock => item.desc,
        ToolKind::Stub => "Currently Unavailable",
    };

    let about = Paragraph::new(status)
        .block(Block::default().title("About").borders(Borders::ALL))
        .wrap(Wrap { trim: true });
    frame.render_widget(about, cols[1]);
}

fn draw_clock(frame: &mut Frame, area: ratatui::layout::Rect) {
    let now = chrono::Local::now();
    let text = format!(
        "\n\n{}\n\n{}",
        now.format("%H:%M:%S"),
        now.format("%A, %d %B, %Y")
    );

    let clock = Paragraph::new(Span::styled(
        text,
        Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::BOLD),
    ))
    .block(Block::default().title("Clock").borders(Borders::ALL))
    .alignment(Alignment::Center);
    frame.render_widget(clock, area);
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
