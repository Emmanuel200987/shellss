use anyhow::{Context, Result, bail};
use reqwest::Url;
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncWriteExt;

pub fn http_url(input: &str) -> Result<Url> {
    let url = Url::parse(input).context("Invalid URL")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!("An HTTP(S) URL without credentials is required");
    }
    Ok(url)
}

pub fn audio_target(input: &str, directory: &Path) -> Result<PathBuf> {
    let url = http_url(input)?;
    let ext = Path::new(url.path())
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .context("The audio URL must have a supported extension")?;
    if !matches!(
        ext.as_str(),
        "mp3" | "flac" | "wav" | "ogg" | "oga" | "m4a" | "aac"
    ) {
        bail!("Unsupported audio extension");
    }
    let mut hash = DefaultHasher::new();
    input.hash(&mut hash);
    Ok(directory.join(format!("audio-{:016x}.{ext}", hash.finish())))
}

pub async fn audio(input: &str, directory: &Path) -> Result<PathBuf> {
    let url = http_url(input)?;
    let target = audio_target(input, directory)?;
    tokio::fs::create_dir_all(directory).await?;
    if target.is_file() {
        return Ok(target);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Connection error"))?;
    if !response.status().is_success() {
        bail!("HTTP {}", response.status());
    }
    let temp = tempfile::NamedTempFile::new_in(directory)?;
    let mut file = tokio::fs::File::from_std(temp.reopen()?);
    let mut size = 0_u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| anyhow::anyhow!("Download interrupted"))?
    {
        size += chunk.len() as u64;
        if size > 512 * 1024 * 1024 {
            bail!("Download exceeds 512 MiB");
        }
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    drop(file);
    temp.persist_noclobber(&target)
        .context("Could not save audio without overwriting")?;
    Ok(target)
}

pub async fn video(input: &str, directory: &Path) -> Result<PathBuf> {
    tokio::fs::create_dir_all(directory).await?;
    if Path::new(input).is_file() {
        let source = std::fs::canonicalize(input)?;
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("video");
        let target = directory.join(format!("{stem}.mkv"));
        let temp = tempfile::Builder::new()
            .suffix(".mkv")
            .tempfile_in(directory)?;
        let status = tokio::process::Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-y", "-i"])
            .arg(source)
            .args(["-map", "0:v?", "-map", "0:a?", "-c", "copy"])
            .arg(temp.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .context("ffmpeg is required")?;
        if !status.success() {
            bail!("ffmpeg could not process the video");
        }
        temp.persist_noclobber(&target)
            .context("The destination exists or could not be saved")?;
        return Ok(target);
    }
    let url = http_url(input)?;
    let output = tokio::process::Command::new("yt-dlp")
        .args([
            "--no-playlist",
            "--no-overwrites",
            "--no-simulate",
            "--no-progress",
            "-f",
            "bestvideo*+bestaudio/best",
            "--merge-output-format",
            "mkv",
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
        .output()
        .await
        .context("yt-dlp is required")?;
    if !output.status.success() {
        bail!("yt-dlp could not download the video. Check access, format and version");
    }
    let path = String::from_utf8(output.stdout)?
        .lines()
        .last()
        .map(str::to_owned)
        .context("yt-dlp did not report the output path")?;
    Ok(PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_http_without_credentials() {
        assert!(http_url("https://example.org/song.mp3").is_ok());
        assert!(http_url("file:///tmp/a").is_err());
        assert!(http_url("https://user:pass@example.org").is_err());
    }
}
