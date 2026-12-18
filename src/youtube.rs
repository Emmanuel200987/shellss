use crate::model::{Source, Track};
use anyhow::{Context, Result, bail};
use serde_json::Value;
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
