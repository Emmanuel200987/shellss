use crate::{
    config::Config,
    model::{Source, Track},
};
use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde_json::Value;
use std::{path::Path, time::Duration};
use walkdir::WalkDir;

pub fn audio_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("mp3" | "flac" | "wav" | "ogg" | "oga" | "m4a" | "aac")
    )
}

pub fn library(root: &Path, query: &str) -> Vec<Track> {
    let query = query.to_lowercase();
    let mut tracks: Vec<_> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && audio_file(e.path()))
        .filter_map(|e| {
            let title = e.path().file_stem()?.to_string_lossy().into_owned();
            if !title.to_lowercase().contains(&query) {
                return None;
            }
            Some(Track {
                title,
                source: Source::Local(e.into_path()),
            })
        })
        .collect();
    tracks.sort_by(|a, b| a.title.cmp(&b.title));
    tracks
}

fn client() -> Result<Client> {
    Ok(Client::builder().timeout(Duration::from_secs(15)).build()?)
}

async fn json(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    if !status.is_success() {
        bail!("HTTP {status}");
    }
    response
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Invalid JSON response"))
}

async fn youtube(http: &Client, query: &str) -> Result<Vec<Track>> {
    let key = std::env::var("YOUTUBE_API_KEY").context("Missing YOUTUBE_API_KEY")?;
    let response = http
        .get("https://www.googleapis.com/youtube/v3/search")
        .query(&[
            ("part", "snippet"),
            ("type", "video"),
            ("maxResults", "15"),
            ("q", query),
            ("key", &key),
        ])
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("YouTube connection error"))?;
    let data = json(response).await?;
    Ok(data["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item["id"]["videoId"].as_str()?;
            let title = item["snippet"]["title"].as_str()?;
            Some(Track {
                title: title
                    .replace("&amp;", "&")
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'"),
                source: Source::Youtube(format!("https://www.youtube.com/watch?v={id}")),
            })
        })
        .collect())
}

async fn spotify(http: &Client, query: &str) -> Result<Vec<Track>> {
    let token = if crate::spotify::logged_in() {
        crate::spotify::access_token().await?
    } else {
        let id = std::env::var("SPOTIFY_CLIENT_ID").context("Missing SPOTIFY_CLIENT_ID")?;
        let secret =
            std::env::var("SPOTIFY_CLIENT_SECRET").context("Missing SPOTIFY_CLIENT_SECRET")?;
        let response = http
            .post("https://accounts.spotify.com/api/token")
            .basic_auth(id, Some(secret))
            .form(&[("grant_type", "client_credentials")])
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("Spotify connection error"))?;
        json(response).await?["access_token"]
            .as_str()
            .context("Invalid token")?
            .to_owned()
    };
    let response = http
        .get("https://api.spotify.com/v1/search")
        .bearer_auth(token)
        .query(&[("q", query), ("type", "track"), ("limit", "10")])
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Spotify connection error"))?;
    let data = json(response).await?;
    Ok(data["tracks"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let name = item["name"].as_str()?;
            let url = item["external_urls"]["spotify"].as_str()?;
            let artists = item["artists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Some(Track {
                title: format!("{name} — {artists}"),
                source: Source::Spotify(url.into()),
            })
        })
        .collect())
}

pub fn spotify_enabled() -> bool {
    crate::spotify::logged_in()
        || (std::env::var_os("SPOTIFY_CLIENT_ID").is_some()
            && std::env::var_os("SPOTIFY_CLIENT_SECRET").is_some())
}

pub async fn youtube_search(query: &str) -> Result<Vec<Track>> {
    if std::env::var_os("YOUTUBE_API_KEY").is_some() {
        youtube(&client()?, query).await
    } else {
        crate::youtube::search(query).await
    }
}

pub async fn spotify_search(query: &str) -> Result<Vec<Track>> {
    spotify(&client()?, query).await
}

pub async fn search(config: Config, query: String) -> (Vec<Track>, Vec<String>) {
    let root = config.paths.music.clone();
    let local_query = query.clone();
    let local = tokio::task::spawn_blocking(move || library(&root, &local_query));
    let mut tracks = local.await.unwrap_or_default();
    tracks.extend(
        config
            .streams
            .iter()
            .filter(|s| s.name.to_lowercase().contains(&query.to_lowercase()))
            .map(|s| Track {
                title: s.name.clone(),
                source: Source::Stream(s.url.clone()),
            }),
    );
    let mut errors = Vec::new();
    if query.trim().is_empty() {
        return (tracks, errors);
    }
    let (yt, sp) = tokio::join!(
        async {
            if config.catalog.youtube {
                youtube_search(&query).await
            } else {
                Ok(Vec::new())
            }
        },
        async {
            if config.catalog.spotify && spotify_enabled() {
                spotify_search(&query).await
            } else {
                Ok(Vec::new())
            }
        }
    );
    for (name, result) in [("YouTube", yt), ("Spotify", sp)] {
        match result {
            Ok(items) => tracks.extend(items),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    (tracks, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_audio_extensions() {
        assert!(audio_file(Path::new("Song.MP3")));
        assert!(!audio_file(Path::new("video.mp4")));
    }
}
