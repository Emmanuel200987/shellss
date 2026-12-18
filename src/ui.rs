use crate::{
    audio::Player,
    catalog,
    config::{Config, color},
    download,
    mascot::{self, Mood},
    model::{Source, Track},
};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rand::Rng;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

enum Message {
    Search(u64, Vec<Track>, Vec<String>),
    Download(Result<std::path::PathBuf>),
}

struct App {
    config: Config,
    player: Player,
    library: Vec<Track>,
    results: Vec<Track>,
    queue: VecDeque<Track>,
    history: Vec<Track>,
    current: Option<Track>,
    selected: usize,
    queue_selected: usize,
    queue_focus: bool,
    editing: bool,
    query: String,
    generation: u64,
    deadline: Option<Instant>,
    searching: bool,
    downloading: bool,
    offline: bool,
    repeat: bool,
    shuffle: bool,
    status: String,
}

fn key_name(key: KeyEvent) -> String {
    let base = match key.code {
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "backtab".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Backspace => "backspace".into(),
        _ => return String::new(),
    };
    if base == " " {
        return "space".into();
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        format!("ctrl+{base}")
    } else {
        base
    }
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

impl App {
    fn new(config: Config) -> Self {
        let library = catalog::library(&config.paths.music, "");
        let mut app = Self {
            config,
            player: Player::default(),
            results: Vec::new(),
            library,
            queue: VecDeque::new(),
            history: Vec::new(),
            current: None,
            selected: 0,
            queue_selected: 0,
            queue_focus: false,
            editing: false,
            query: String::new(),
            generation: 0,
            deadline: None,
            searching: false,
            downloading: false,
            offline: false,
            repeat: false,
            shuffle: false,
            status: "Ready".into(),
        };
        app.filter();
        app
    }

    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        self.results = self
            .library
            .iter()
            .filter(|t| t.title.to_lowercase().contains(&query))
            .cloned()
            .collect();
        self.results.extend(
            self.config
                .streams
                .iter()
                .filter(|s| s.name.to_lowercase().contains(&query))
                .map(|s| Track {
                    title: s.name.clone(),
                    source: Source::Stream(s.url.clone()),
                }),
        );
        self.selected = 0;
    }

    fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.searching = false;
        self.deadline = Some(Instant::now() + Duration::from_millis(400));
        self.filter();
    }

    fn tick_search(&mut self, tx: &mpsc::UnboundedSender<Message>) {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            self.deadline = None;
            if self.query.trim().is_empty() {
                return;
            }
            self.searching = true;
            let config = self.config.clone();
            let query = self.query.clone();
            let generation = self.generation;
            let tx = tx.clone();
            tokio::spawn(async move {
                let (tracks, errors) = catalog::search(config, query).await;
                let _ = tx.send(Message::Search(generation, tracks, errors));
            });
        }
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::Search(generation, tracks, errors) if generation == self.generation => {
                self.searching = false;
                self.offline = errors.iter().any(|e| e.contains("connection"));
                self.results = tracks;
                self.selected = self.selected.min(self.results.len().saturating_sub(1));
                self.status = if errors.is_empty() {
                    format!("{} results", self.results.len())
                } else {
                    errors.join(" · ")
                };
            }
            Message::Search(..) => {}
            Message::Download(result) => {
                self.downloading = false;
                self.status = match result {
                    Ok(path) => format!("Saved: {}", path.display()),
                    Err(e) => format!("Download: {e}"),
                };
                self.library = catalog::library(&self.config.paths.music, "");
                self.changed();
            }
        }
    }

    fn selected_track(&self) -> Option<Track> {
        if self.queue_focus {
            self.queue.get(self.queue_selected).cloned()
        } else {
            self.results.get(self.selected).cloned()
        }
    }

    fn start(&mut self, track: Track, remember: bool) {
        let result = match &track.source {
            Source::Local(path) => self.player.play_file(path),
            Source::Stream(url) => {
                let cached = download::audio_target(url, &self.config.paths.music)
                    .ok()
                    .filter(|path| path.is_file());
                if let Some(path) = cached {
                    self.player.play_file(&path)
                } else {
                    self.player.play_stream(url)
                }
            }
            Source::Youtube(_) | Source::Spotify(_) => {
                self.status = "Metadata only. Use shellss search to see the link.".into();
                return;
            }
        };
        match result {
            Ok(()) => {
                if remember {
                    if let Some(old) = self.current.take() {
                        self.history.push(old);
                    }
                }
                self.status = format!("Playing: {}", track.title);
                self.current = Some(track);
            }
            Err(e) => self.status = format!("Audio: {e}"),
        }
    }

    fn next(&mut self, automatic: bool) {
        if automatic && self.repeat {
            if let Some(track) = self.current.clone() {
                self.start(track, false);
            }
            return;
        }
        let track = if !self.queue.is_empty() {
            let index = if self.shuffle {
                rand::thread_rng().gen_range(0..self.queue.len())
            } else {
                0
            };
            self.queue_selected = 0;
            self.queue.remove(index)
        } else {
            let playable: Vec<_> = self
                .results
                .iter()
                .filter(|t| matches!(t.source, Source::Local(_) | Source::Stream(_)))
                .cloned()
                .collect();
            let current = self
                .current
                .as_ref()
                .and_then(|c| playable.iter().position(|t| t.source == c.source));
            if self.shuffle && playable.len() > 1 {
                let choices: Vec<_> = playable
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| Some(*i) != current)
                    .collect();
                Some(
                    choices[rand::thread_rng().gen_range(0..choices.len())]
                        .1
                        .clone(),
                )
            } else {
                let index = current.map_or(0, |i| i + 1);
                playable.get(index).cloned().or_else(|| {
                    if self.repeat || !automatic {
                        playable.first().cloned()
                    } else {
                        None
                    }
                })
            }
        };
        if let Some(track) = track {
            self.start(track, true);
        } else if automatic {
            self.player.stop();
            self.current = None;
            self.status = "Playback finished".into();
        }
    }

    fn download(&mut self, tx: &mpsc::UnboundedSender<Message>) {
        if self.downloading {
            return;
        }
        let Some(track) = self.selected_track() else {
            return;
        };
        let paths = self.config.paths.clone();
        if !matches!(track.source, Source::Stream(_) | Source::Youtube(_)) {
            self.status = "Select a radio with a file URL or a YouTube result.".into();
            return;
        }
        self.downloading = true;
        self.status = "Downloading…".into();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match track.source {
                Source::Stream(url) => download::audio(&url, &paths.music).await,
                Source::Youtube(url) => download::video(&url, &paths.videos).await,
                _ => unreachable!(),
            };
            let _ = tx.send(Message::Download(result));
        });
    }

    fn key(&mut self, key: KeyEvent, tx: &mpsc::UnboundedSender<Message>) -> bool {
        let name = key_name(key);
        if name == "ctrl+c" || name == self.config.keys.quit {
            return false;
        }
        if self.editing {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.editing = false,
                KeyCode::Backspace => {
                    self.query.pop();
                    self.changed();
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.query.push(c);
                    self.changed();
                }
                _ => {}
            }
            return true;
        }
        let keys = &self.config.keys;
        if name == keys.search {
            self.editing = true;
            self.queue_focus = false;
        } else if name == keys.focus {
            self.queue_focus = !self.queue_focus;
        } else if name == "up" || name == "down" {
            let (index, len) = if self.queue_focus {
                (&mut self.queue_selected, self.queue.len())
            } else {
                (&mut self.selected, self.results.len())
            };
            if name == "up" {
                *index = index.saturating_sub(1);
            } else {
                *index = (*index + 1).min(len.saturating_sub(1));
            }
        } else if name == "enter" {
            if self.queue_focus {
                if let Some(track) = self.queue.remove(self.queue_selected) {
                    self.queue_selected =
                        self.queue_selected.min(self.queue.len().saturating_sub(1));
                    self.start(track, true);
                }
            } else if let Some(track) = self.selected_track() {
                self.start(track, true);
            }
        } else if name == keys.play {
            if self.current.is_some() && !self.player.ended() {
                self.player.toggle();
            } else if let Some(track) = self.selected_track() {
                self.start(track, true);
            }
        } else if name == keys.next {
            self.next(false);
        } else if name == keys.previous {
            if let Some(track) = self.history.pop() {
                self.start(track, false);
            } else if let Some(track) = self.current.clone() {
                self.start(track, false);
            }
        } else if name == keys.volume_up {
            self.player.adjust(0.05);
        } else if name == keys.volume_down {
            self.player.adjust(-0.05);
        } else if name == keys.repeat {
            self.repeat = !self.repeat;
        } else if name == keys.shuffle {
            self.shuffle = !self.shuffle;
        } else if name == keys.queue {
            if let Some(track) = self.selected_track() {
                if matches!(track.source, Source::Local(_) | Source::Stream(_)) {
                    self.queue.push_back(track);
                    self.status = "Added to queue".into();
                } else {
                    self.status = "This result contains metadata only".into();
                }
            }
        } else if name == keys.download {
            self.download(tx);
        }
        true
    }
}

fn draw(frame: &mut Frame, app: &App, tick: usize) {
    let theme = &app.config.theme;
    let accent = color(&theme.accent);
    let muted = color(&theme.muted);
    let base = Style::default()
        .fg(color(&theme.text))
        .bg(color(&theme.background));
    frame.render_widget(Block::default().style(base), frame.area());
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(5),
            Constraint::Length(5),
        ])
        .split(frame.area());
    let search = Paragraph::new(format!(
        "{}{}",
        clean(&app.query),
        if app.editing { "▏" } else { "" }
    ))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Search ")
            .border_style(Style::default().fg(if app.editing { accent } else { muted })),
    );
    frame.render_widget(search, rows[0]);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(rows[1]);
    let list = |title: &str, tracks: Vec<&Track>, focused: bool| {
        List::new(
            tracks
                .into_iter()
                .map(|t| ListItem::new(format!("[{}] {}", t.kind(), clean(&t.title))))
                .collect::<Vec<_>>(),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" {title} "))
                .border_style(Style::default().fg(if focused { accent } else { muted })),
        )
        .highlight_style(Style::default().fg(accent).add_modifier(Modifier::BOLD))
        .highlight_symbol("› ")
    };
    let mut selected = ListState::default().with_selected(if app.results.is_empty() {
        None
    } else {
        Some(app.selected)
    });
    let mut queue = ListState::default().with_selected(if app.queue.is_empty() {
        None
    } else {
        Some(app.queue_selected)
    });
    frame.render_stateful_widget(
        list("Results", app.results.iter().collect(), !app.queue_focus),
        columns[0],
        &mut selected,
    );
    frame.render_stateful_widget(
        list("Queue", app.queue.iter().collect(), app.queue_focus),
        columns[1],
        &mut queue,
    );
    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(17), Constraint::Min(1)])
        .split(rows[2]);
    let mood = if app.downloading {
        Mood::Downloading
    } else if app.searching || app.editing {
        Mood::Searching
    } else if app.player.playing() {
        Mood::Playing
    } else if app.offline {
        Mood::Offline
    } else {
        Mood::Idle
    };
    frame.render_widget(
        Paragraph::new(mascot::frame(mood, tick))
            .style(Style::default().fg(accent))
            .block(Block::default().borders(Borders::ALL).title(" cat ")),
        bottom[0],
    );
    let title = app
        .current
        .as_ref()
        .map_or("Nothing playing".into(), |t| clean(&t.title));
    frame.render_widget(
        Paragraph::new(format!(
            "{} · Vol {:.0}% · repeat {} · shuffle {}\n{}",
            title,
            app.player.volume * 100.0,
            if app.repeat { "yes" } else { "no" },
            if app.shuffle { "yes" } else { "no" },
            clean(&app.status)
        ))
        .block(Block::default().borders(Borders::ALL).title(" Player ")),
        bottom[1],
    );
    let k = &app.config.keys;
    frame.render_widget(Paragraph::new(format!("{} search · ↑↓ move · Enter open · {} play · {}/{} next/prev · {}/{} vol · {} repeat · {} shuffle · {} queue · {} download · {} focus · {} quit",
        k.search, k.play, k.next, k.previous, k.volume_up, k.volume_down, k.repeat, k.shuffle, k.queue, k.download, k.focus, k.quit))
        .style(Style::default().fg(muted)).wrap(ratatui::widgets::Wrap { trim: true })
        .block(Block::default().borders(Borders::ALL)), rows[3]);
}

pub async fn run(config: Config) -> Result<()> {
    let mut terminal: DefaultTerminal = ratatui::init();
    let result = run_loop(&mut terminal, config).await;
    ratatui::restore();
    result
}

async fn run_loop(terminal: &mut DefaultTerminal, config: Config) -> Result<()> {
    let mut app = App::new(config);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut tick = 0;
    loop {
        while let Ok(message) = rx.try_recv() {
            app.message(message);
        }
        app.tick_search(&tx);
        if app.player.ended() && app.current.is_some() {
            if app.player.stream_failed() {
                app.player.stop();
                app.current = None;
                app.offline = true;
                app.status =
                    "Could not connect to the stream. The local library is still available.".into();
            } else {
                app.next(true);
            }
        }
        terminal.draw(|frame| draw(frame, &app, tick))?;
        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press && !app.key(key, &tx) {
                    break;
                }
            }
        }
        tick = tick.wrapping_add(1);
        tokio::task::yield_now().await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventState;
    use ratatui::{Terminal, backend::TestBackend};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn search_and_queue_work_without_network() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Piano.mp3"), []).unwrap();
        std::fs::write(dir.path().join("Other.wav"), []).unwrap();
        let mut config = Config::default();
        config.paths.music = dir.path().to_owned();
        let mut app = App::new(config);
        let (tx, _) = mpsc::unbounded_channel();
        assert_eq!(app.results.len(), 2);
        app.key(key(KeyCode::Char('/')), &tx);
        app.key(key(KeyCode::Char('P')), &tx);
        app.key(key(KeyCode::Enter), &tx);
        assert_eq!(app.results.len(), 1);
        app.key(key(KeyCode::Char('q')), &tx);
        assert_eq!(app.queue.len(), 1);
        app.key(key(KeyCode::Tab), &tx);
        assert!(app.queue_focus);
        let mut terminal = Terminal::new(TestBackend::new(100, 25)).unwrap();
        terminal.draw(|frame| draw(frame, &app, 0)).unwrap();
    }
}
