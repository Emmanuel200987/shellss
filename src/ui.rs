use crate::{
    audio::Player,
    catalog,
    config::{Config, color},
    download,
    mascot::{self, Mood},
    model::{Source, Track},
    playlist, spotify, youtube,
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
    Provider(u64, &'static str, Result<Vec<Track>>),
    Download(Result<std::path::PathBuf>),
    Youtube(u64, Result<String>),
    Spotify(u64, RemoteReply, Result<Option<spotify::Playback>>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RemoteReply {
    Started,
    Control,
    Poll,
    Silent,
}

type RemoteCommand = (u64, RemoteReply, spotify::Command);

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
    remote: Option<mpsc::UnboundedSender<RemoteCommand>>,
    messages: Option<mpsc::UnboundedSender<Message>>,
    playback_generation: u64,
    resolving: bool,
    remote_playing: bool,
    remote_ready: bool,
    remote_seen: bool,
    remote_misses: u8,
    poll_pending: bool,
    last_poll: Instant,
    playlist_view: Option<String>,
    search_tasks: Vec<tokio::task::JoinHandle<()>>,
    pending_searches: usize,
    search_errors: Vec<String>,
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
            remote: None,
            messages: None,
            playback_generation: 0,
            resolving: false,
            remote_playing: false,
            remote_ready: false,
            remote_seen: false,
            remote_misses: 0,
            poll_pending: false,
            last_poll: Instant::now(),
            playlist_view: None,
            search_tasks: Vec::new(),
            pending_searches: 0,
            search_errors: Vec::new(),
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
        self.cancel_search();
        self.generation = self.generation.wrapping_add(1);
        self.searching = false;
        self.deadline = Some(Instant::now() + Duration::from_millis(250));
        self.filter();
    }

    fn cancel_search(&mut self) {
        for task in self.search_tasks.drain(..) {
            task.abort();
        }
        self.pending_searches = 0;
        self.search_errors.clear();
        self.searching = false;
    }

    fn tick_search(&mut self, tx: &mpsc::UnboundedSender<Message>) {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            self.deadline = None;
            if self.query.trim().is_empty() {
                return;
            }
            let generation = self.generation;
            if self.config.catalog.youtube {
                let query = self.query.clone();
                let tx = tx.clone();
                self.pending_searches += 1;
                self.search_tasks.push(tokio::spawn(async move {
                    let result = catalog::youtube_search(&query).await;
                    let _ = tx.send(Message::Provider(generation, "YouTube", result));
                }));
            }
            if self.config.catalog.spotify && catalog::spotify_enabled() {
                let query = self.query.clone();
                let tx = tx.clone();
                self.pending_searches += 1;
                self.search_tasks.push(tokio::spawn(async move {
                    let result = catalog::spotify_search(&query).await;
                    let _ = tx.send(Message::Provider(generation, "Spotify", result));
                }));
            }
            self.searching = self.pending_searches > 0;
        }
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::Provider(generation, provider, result) if generation == self.generation => {
                self.pending_searches = self.pending_searches.saturating_sub(1);
                self.searching = self.pending_searches > 0;
                match result {
                    Ok(tracks) => {
                        self.offline = false;
                        for track in tracks {
                            if !self.results.iter().any(|t| t.source == track.source) {
                                self.results.push(track);
                            }
                        }
                    }
                    Err(error) => {
                        let error = format!("{provider}: {error}");
                        self.offline |= error.contains("connection");
                        self.search_errors.push(error);
                    }
                }
                self.status = if self.search_errors.is_empty() {
                    format!(
                        "{} results{}",
                        self.results.len(),
                        if self.searching {
                            " · searching…"
                        } else {
                            ""
                        }
                    )
                } else {
                    self.search_errors.join(" · ")
                };
            }
            Message::Provider(..) => {}
            Message::Download(result) => {
                self.downloading = false;
                self.status = match result {
                    Ok(path) => format!("Saved: {}", path.display()),
                    Err(e) => format!("Download: {e}"),
                };
                self.library = catalog::library(&self.config.paths.music, "");
                if self.playlist_view.is_some() {
                    let status = self.status.clone();
                    self.open_playlist();
                    self.status = status;
                } else if self.query.is_empty() {
                    self.filter();
                }
            }
            Message::Youtube(generation, result) if generation == self.playback_generation => {
                self.resolving = false;
                let result = result.and_then(|url| self.player.play_stream(&url));
                if let Err(error) = result {
                    self.current = None;
                    self.status = format!("YouTube: {error}");
                } else {
                    self.status = "Playing YouTube".into();
                }
            }
            Message::Spotify(generation, reply, result)
                if generation == self.playback_generation =>
            {
                if reply == RemoteReply::Silent {
                    return;
                }
                if reply == RemoteReply::Poll {
                    self.poll_pending = false;
                }
                match result {
                    Err(error) => {
                        self.status = format!("Spotify: {error}");
                        if reply == RemoteReply::Started {
                            self.current = None;
                            self.remote_ready = false;
                            self.remote_playing = false;
                        }
                    }
                    Ok(playback) => match reply {
                        RemoteReply::Started => {
                            self.remote_ready = true;
                            self.last_poll = Instant::now();
                            self.status = "Playing on Spotify Connect".into();
                        }
                        RemoteReply::Poll => {
                            let expected = self.current.as_ref().and_then(|t| match &t.source {
                                Source::Spotify(url) => spotify::track_uri(url).ok(),
                                _ => None,
                            });
                            if let Some(state) = playback {
                                if state.uri == expected && expected.is_some() {
                                    self.remote_seen = true;
                                    self.remote_misses = 0;
                                    self.remote_playing = state.playing;
                                } else if self.remote_seen {
                                    self.next(true);
                                } else {
                                    self.remote_misses = self.remote_misses.saturating_add(1);
                                }
                            } else {
                                self.remote_misses = self.remote_misses.saturating_add(1);
                            }
                            if self.remote_misses >= 3 {
                                self.current = None;
                                self.remote_ready = false;
                                self.remote_playing = false;
                                self.status =
                                    "Spotify playback was not detected. Open a Spotify device."
                                        .into();
                            }
                        }
                        _ => {}
                    },
                }
            }
            _ => {}
        }
    }

    fn selected_track(&self) -> Option<Track> {
        if self.queue_focus {
            self.queue.get(self.queue_selected).cloned()
        } else {
            self.results.get(self.selected).cloned()
        }
    }

    fn remote_command(&self, reply: RemoteReply, command: spotify::Command) {
        if let Some(remote) = &self.remote {
            let _ = remote.send((self.playback_generation, reply, command));
        }
    }

    fn commit_track(&mut self, track: Track, remember: bool) {
        if matches!(
            self.current.as_ref().map(|t| &t.source),
            Some(Source::Spotify(_))
        ) {
            self.remote_command(RemoteReply::Silent, spotify::Command::Pause);
        }
        self.playback_generation = self.playback_generation.wrapping_add(1);
        if remember {
            if let Some(old) = self.current.take() {
                self.history.push(old);
            }
        }
        self.current = Some(track);
        self.resolving = false;
        self.remote_ready = false;
        self.remote_seen = false;
        self.remote_misses = 0;
        self.poll_pending = false;
        self.remote_playing = false;
    }

    fn start(&mut self, track: Track, remember: bool) {
        if let Source::Youtube(url) = &track.source {
            let url = url.clone();
            let Some(messages) = self.messages.clone() else {
                return;
            };
            self.player.stop();
            self.commit_track(track, remember);
            self.resolving = true;
            self.status = "Connecting to YouTube…".into();
            let generation = self.playback_generation;
            tokio::spawn(async move {
                let result = youtube::resolve(&url).await;
                let _ = messages.send(Message::Youtube(generation, result));
            });
            return;
        }
        if let Source::Spotify(url) = &track.source {
            if !spotify::logged_in() {
                self.status = "Run shellss spotify-login --client-id YOUR_CLIENT_ID first".into();
                return;
            }
            let url = url.clone();
            self.player.stop();
            self.commit_track(track, remember);
            self.remote_playing = true;
            self.status = "Connecting to Spotify…".into();
            self.remote_command(RemoteReply::Started, spotify::Command::Play(url));
            return;
        }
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
            Source::Youtube(_) | Source::Spotify(_) => unreachable!(),
        };
        match result {
            Ok(()) => {
                self.status = format!("Playing: {}", track.title);
                self.commit_track(track, remember);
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
                .filter(|t| !matches!(&t.source, Source::Spotify(_)) || spotify::logged_in())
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
        let name = match playlist::active(&paths.music) {
            Ok(name) => name,
            Err(error) => {
                self.status = format!("Playlist: {error}");
                return;
            }
        };
        if let Source::Local(path) = &track.source {
            self.status = match playlist::add_local(&paths.music, &name, path) {
                Ok(()) => format!("Added to {name}"),
                Err(error) => format!("Playlist: {error}"),
            };
            return;
        }
        if matches!(&track.source, Source::Spotify(_)) {
            self.status =
                "Spotify audio cannot be downloaded. Press a to save the Spotify reference.".into();
            return;
        }
        if !matches!(track.source, Source::Stream(_) | Source::Youtube(_)) {
            self.status = "Select a radio with a file URL or a YouTube result.".into();
            return;
        }
        self.downloading = true;
        self.status = format!("Downloading audio to {name}…");
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match (playlist::audio_dir(&paths.music, &name), track.source) {
                (Ok(dir), Source::Stream(url)) => download::audio(&url, &dir).await,
                (Ok(dir), Source::Youtube(url)) => youtube::download_audio(&url, &dir).await,
                (Err(error), _) => Err(error),
                _ => unreachable!(),
            };
            let result = result.and_then(|path| {
                playlist::add_local(&paths.music, &name, &path)?;
                Ok(path)
            });
            let _ = tx.send(Message::Download(result));
        });
    }

    fn open_playlist(&mut self) {
        let root = &self.config.paths.music;
        let result = playlist::active(root).and_then(|name| {
            playlist::create(root, &name)?;
            let tracks = playlist::load(root, &name)?;
            Ok((name, tracks))
        });
        match result {
            Ok((name, tracks)) => {
                self.cancel_search();
                self.generation = self.generation.wrapping_add(1);
                self.deadline = None;
                self.searching = false;
                self.playlist_view = Some(name.clone());
                self.results = tracks;
                self.selected = 0;
                self.queue_focus = false;
                self.status = format!("Playlist: {name}");
            }
            Err(error) => self.status = format!("Playlist: {error}"),
        }
    }

    fn add_to_playlist(&mut self) {
        let Some(track) = self.selected_track() else {
            return;
        };
        let root = &self.config.paths.music;
        let result = playlist::active(root).and_then(|name| {
            playlist::add_many(root, &name, vec![track])?;
            Ok(name)
        });
        self.status = match result {
            Ok(name) => format!("Added to {name}"),
            Err(error) => format!("Playlist: {error}"),
        };
        if self.playlist_view.is_some() {
            self.open_playlist();
        }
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
            if self.playlist_view.take().is_some() {
                self.query.clear();
                self.filter();
            }
            self.editing = true;
            self.queue_focus = false;
        } else if name == "l" {
            self.open_playlist();
        } else if name == "a" {
            self.add_to_playlist();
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
            if matches!(
                self.current.as_ref().map(|t| &t.source),
                Some(Source::Spotify(_))
            ) {
                if self.remote_ready {
                    self.remote_playing = !self.remote_playing;
                    let command = if self.remote_playing {
                        spotify::Command::Resume
                    } else {
                        spotify::Command::Pause
                    };
                    self.remote_command(RemoteReply::Control, command);
                }
            } else if self.resolving {
                self.status = "Connecting to YouTube…".into();
            } else if self.current.is_some() && !self.player.ended() {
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
            if matches!(
                self.current.as_ref().map(|t| &t.source),
                Some(Source::Spotify(_))
            ) {
                self.remote_command(
                    RemoteReply::Control,
                    spotify::Command::Volume((self.player.volume * 100.0).round() as u8),
                );
            }
        } else if name == keys.volume_down {
            self.player.adjust(-0.05);
            if matches!(
                self.current.as_ref().map(|t| &t.source),
                Some(Source::Spotify(_))
            ) {
                self.remote_command(
                    RemoteReply::Control,
                    spotify::Command::Volume((self.player.volume * 100.0).round() as u8),
                );
            }
        } else if name == keys.repeat {
            self.repeat = !self.repeat;
        } else if name == keys.shuffle {
            self.shuffle = !self.shuffle;
        } else if name == keys.queue {
            if let Some(track) = self.selected_track() {
                if !matches!(&track.source, Source::Spotify(_)) || spotify::logged_in() {
                    self.queue.push_back(track);
                    self.status = "Added to queue".into();
                } else {
                    self.status = "Sign in to Spotify before adding this track".into();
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
        list(
            app.playlist_view.as_deref().unwrap_or("Results"),
            app.results.iter().collect(),
            !app.queue_focus,
        ),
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
    } else if app.searching || app.editing || app.resolving {
        Mood::Searching
    } else if app.player.playing() || app.remote_playing {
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
    frame.render_widget(Paragraph::new(format!("{} search · ↑↓ move · Enter open · {} play · {}/{} next/prev · {}/{} vol · {} repeat · {} shuffle · {} queue · {} download · a add · l playlist · {} focus · {} quit",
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
    let (remote_tx, mut remote_rx) = mpsc::unbounded_channel::<RemoteCommand>();
    app.remote = Some(remote_tx);
    app.messages = Some(tx.clone());
    let remote_messages = tx.clone();
    tokio::spawn(async move {
        while let Some((generation, reply, command)) = remote_rx.recv().await {
            let result = spotify::execute(command).await;
            if reply != RemoteReply::Silent {
                let _ = remote_messages.send(Message::Spotify(generation, reply, result));
            }
        }
    });
    let mut tick = 0;
    loop {
        while let Ok(message) = rx.try_recv() {
            app.message(message);
        }
        app.tick_search(&tx);
        if app.remote_ready
            && !app.poll_pending
            && app.last_poll.elapsed() >= Duration::from_secs(3)
        {
            app.poll_pending = true;
            app.last_poll = Instant::now();
            app.remote_command(RemoteReply::Poll, spotify::Command::Poll);
        }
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

    #[test]
    fn playlist_keys_persist_selected_tracks() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Piano.mp3"), []).unwrap();
        let mut config = Config::default();
        config.paths.music = dir.path().to_owned();
        let mut app = App::new(config);
        let (tx, _) = mpsc::unbounded_channel();
        app.key(key(KeyCode::Char('a')), &tx);
        app.key(key(KeyCode::Char('l')), &tx);
        assert_eq!(app.playlist_view.as_deref(), Some("Downloads"));
        assert_eq!(app.results.len(), 1);
        app.key(key(KeyCode::Char('/')), &tx);
        assert!(app.playlist_view.is_none());
        assert!(app.editing);
    }

    #[test]
    fn stale_provider_results_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.paths.music = dir.path().to_owned();
        let mut app = App::new(config);
        app.changed();
        app.message(Message::Provider(
            0,
            "YouTube",
            Ok(vec![Track {
                title: "Old".into(),
                source: Source::Youtube("https://www.youtube.com/watch?v=abcdefghijk".into()),
            }]),
        ));
        assert!(app.results.is_empty());
    }
}
