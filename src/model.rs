use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Source {
    Local(PathBuf),
    Stream(String),
    Youtube(String),
    Spotify(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Track {
    pub title: String,
    pub source: Source,
}

impl Track {
    pub fn kind(&self) -> &'static str {
        match self.source {
            Source::Local(_) => "local",
            Source::Stream(_) => "radio",
            Source::Youtube(_) => "YouTube",
            Source::Spotify(_) => "Spotify",
        }
    }
}
