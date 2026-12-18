use anyhow::{Context, Result};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct Config {
    pub paths: Paths,
    pub theme: Theme,
    pub keys: Keys,
    pub catalog: Catalog,
    pub streams: Vec<Stream>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Paths {
    pub music: PathBuf,
    pub videos: PathBuf,
    pub cache: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            music: dirs::audio_dir()
                .unwrap_or_else(|| home.join("Music"))
                .join("shellss"),
            videos: dirs::document_dir()
                .unwrap_or_else(|| home.join("Documents"))
                .join("shellss/Videos"),
            cache: home.join(".cache/shellss"),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Theme {
    pub accent: String,
    pub muted: String,
    pub text: String,
    pub background: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: "cyan".into(),
            muted: "gray".into(),
            text: "white".into(),
            background: "black".into(),
        }
    }
}

pub fn color(value: &str) -> Color {
    match value.to_ascii_lowercase().as_str() {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" => Color::Gray,
        "white" => Color::White,
        _ => Color::Reset,
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Keys {
    pub search: String,
    pub play: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
    pub repeat: String,
    pub shuffle: String,
    pub queue: String,
    pub download: String,
    pub focus: String,
    pub quit: String,
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            search: "/".into(),
            play: "space".into(),
            next: "n".into(),
            previous: "p".into(),
            volume_up: "+".into(),
            volume_down: "-".into(),
            repeat: "r".into(),
            shuffle: "s".into(),
            queue: "q".into(),
            download: "d".into(),
            focus: "tab".into(),
            quit: "ctrl+c".into(),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Catalog {
    pub youtube: bool,
    pub spotify: bool,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            youtube: true,
            spotify: true,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Stream {
    pub name: String,
    pub url: String,
}

pub fn default_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config/shellss/config.toml")
}

fn expand(path: &Path) -> PathBuf {
    if path == Path::new("~") {
        return dirs::home_dir().unwrap_or_else(|| path.to_owned());
    }
    if let Ok(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    path.to_owned()
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let mut config: Self = if path.exists() {
            toml::from_str(
                &std::fs::read_to_string(path).with_context(|| path.display().to_string())?,
            )
            .with_context(|| format!("Invalid configuration: {}", path.display()))?
        } else {
            Self::default()
        };
        config.paths.music = expand(&config.paths.music);
        config.paths.videos = expand(&config.paths.videos);
        config.paths.cache = expand(&config.paths.cache);
        Ok(config)
    }

    pub fn create_dirs(&self) -> Result<()> {
        for path in [&self.paths.music, &self.paths.videos, &self.paths.cache] {
            std::fs::create_dir_all(path).with_context(|| path.display().to_string())?;
        }
        Ok(())
    }
}
