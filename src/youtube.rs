use crate::model::{Source, Track};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

async fn run(args: &[&str]) -> Result<Vec<u8>> {
    let mut command = tokio::process::Command::new("yt-dlp");
    command.args(args).kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(45), command.output())
        .await
        .context("YouTube request timed out")?
        .context("Install yt-dlp to search and play YouTube")?;
    if !output.status.success() {
        bail!(
            "yt-dlp could not access YouTube. Check its installation and supported JavaScript runtime"
        );
    }
    Ok(output.stdout)
}

pub async fn search(query: &str) -> Result<Vec<Track>> {
    let search = format!("ytsearch10:{query}");
    let bytes = run(&[
        "--flat-playlist",
        "--dump-single-json",
        "--no-warnings",
        "--",
        &search,
    ])
    .await?;
    let data: Value = serde_json::from_slice(&bytes).context("Invalid YouTube search response")?;
    Ok(data["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry["id"].as_str()?;
            if id.len() != 11
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            Some(Track {
                title: entry["title"].as_str()?.into(),
                source: Source::Youtube(format!("https://www.youtube.com/watch?v={id}")),
            })
        })
        .collect())
}

pub async fn resolve(url: &str) -> Result<String> {
    let parsed = crate::download::http_url(url)?;
    if parsed.host_str() != Some("www.youtube.com") {
        bail!("Expected a YouTube watch URL");
    }
    let bytes = run(&[
        "--no-playlist",
        "--no-warnings",
        "-f",
        "bestaudio/best",
        "--get-url",
        "--",
        url,
    ])
    .await?;
    let text = String::from_utf8(bytes)?;
    let stream = text
        .lines()
        .next()
        .context("YouTube returned no audio URL")?;
    crate::download::http_url(stream)?;
    Ok(stream.to_owned())
}

fn video_url(input: &str) -> Result<reqwest::Url> {
    let url = crate::download::http_url(input)?;
    let id = match url.host_str() {
        Some("www.youtube.com" | "youtube.com" | "music.youtube.com") if url.path() == "/watch" => {
            url.query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, value)| value.into_owned())
        }
        Some("youtu.be") => url
            .path_segments()
            .and_then(|mut parts| parts.next())
            .map(str::to_owned),
        _ => None,
    }
    .context("Expected a YouTube video URL")?;
    if id.len() != 11
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        bail!("Invalid YouTube video ID");
    }
    Ok(url)
}

pub async fn download_audio(input: &str, directory: &Path) -> Result<PathBuf> {
    let url = video_url(input)?;
    tokio::fs::create_dir_all(directory).await?;
    let output = tokio::process::Command::new("yt-dlp")
        .args([
            "--no-playlist",
            "--no-overwrites",
            "--no-simulate",
            "--no-progress",
            "--extract-audio",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
            "-P",
        ])
        .arg(directory)
        .args([
            "-o",
            "%(title).120B [%(id)s].%(ext)s",
            "--print",
            "after_move:filepath",
            "--",
        ])
        .arg(url.as_str())
        .kill_on_drop(true)
        .output()
        .await
        .context("Install yt-dlp and ffmpeg to download audio")?;
    if !output.status.success() {
        bail!("Audio download failed. Check yt-dlp, ffmpeg and access to the video");
    }
    let stdout = String::from_utf8(output.stdout)?;
    let path = stdout
        .lines()
        .last()
        .context("yt-dlp did not report an audio path")?;
    let path = PathBuf::from(path);
    if !path.is_file() {
        bail!("Downloaded audio file was not found");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_video_links_only() {
        assert!(video_url("https://www.youtube.com/watch?v=abcdefghijk").is_ok());
        assert!(video_url("https://youtu.be/abcdefghijk").is_ok());
        assert!(video_url("https://example.org/watch?v=abcdefghijk").is_err());
        assert!(video_url("https://www.youtube.com/playlist?list=abcdefghijk").is_err());
    }
}
