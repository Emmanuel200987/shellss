use crate::model::{Source, Track};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
struct Playlist {
    name: String,
    tracks: Vec<Track>,
}

fn slug(name: &str) -> Result<String> {
    if name.is_empty()
        || name.len() > 64
        || name.trim() != name
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
    {
        bail!("Playlist names must contain 1–64 letters, digits, spaces, hyphens or underscores");
    }
    Ok(name.to_ascii_lowercase())
}

fn store(root: &Path) -> PathBuf {
    root.join(".shellss").join("playlists")
}

fn file(root: &Path, name: &str) -> Result<PathBuf> {
    Ok(store(root).join(format!("{}.json", slug(name)?)))
}

pub fn audio_dir(root: &Path, name: &str) -> Result<PathBuf> {
    Ok(root.join("playlists").join(format!("p-{}", slug(name)?)))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("Invalid playlist path")?;
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .with_context(|| path.display().to_string())?;
    Ok(())
}

fn read(root: &Path, name: &str) -> Result<Playlist> {
    let path = file(root, name)?;
    let bytes = std::fs::read(&path).with_context(|| format!("Playlist not found: {name}"))?;
    serde_json::from_slice(&bytes).context("Invalid playlist file")
}

fn save(root: &Path, playlist: &Playlist) -> Result<()> {
    let path = file(root, &playlist.name)?;
    let dir = audio_dir(root, &playlist.name)?;
    std::fs::create_dir_all(&dir)?;
    let mut m3u = String::from("#EXTM3U\n");
    for track in &playlist.tracks {
        let title: String = track.title.chars().filter(|c| !c.is_control()).collect();
        let location = match &track.source {
            Source::Local(path) => path
                .strip_prefix(&dir)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned(),
            Source::Stream(url) | Source::Youtube(url) | Source::Spotify(url) => url.clone(),
        };
        if !location.contains(['\n', '\r']) {
            m3u.push_str(&format!("#EXTINF:-1,{title}\n{location}\n"));
        }
    }
    write_atomic(&path, &serde_json::to_vec_pretty(playlist)?)?;
    write_atomic(&dir.join("playlist.m3u8"), m3u.as_bytes())
}

pub fn create(root: &Path, name: &str) -> Result<()> {
    if file(root, name)?.exists() {
        return Ok(());
    }
    save(
        root,
        &Playlist {
            name: name.into(),
            tracks: Vec::new(),
        },
    )
}

pub fn load(root: &Path, name: &str) -> Result<Vec<Track>> {
    Ok(read(root, name)?.tracks)
}

pub fn list(root: &Path) -> Result<Vec<String>> {
    let dir = store(root);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let playlist: Playlist = serde_json::from_slice(&std::fs::read(path)?)?;
            names.push(playlist.name);
        }
    }
    names.sort();
    Ok(names)
}

pub fn active(root: &Path) -> Result<String> {
    let path = store(root).join("active");
    if !path.exists() {
        return Ok("Downloads".into());
    }
    let name = std::fs::read_to_string(path)?;
    slug(&name)?;
    Ok(name)
}

pub fn set_active(root: &Path, name: &str) -> Result<()> {
    create(root, name)?;
    write_atomic(&store(root).join("active"), name.as_bytes())
}

pub fn add_many(root: &Path, name: &str, tracks: Vec<Track>) -> Result<()> {
    create(root, name)?;
    let mut playlist = read(root, name)?;
    for track in tracks {
        if !playlist.tracks.iter().any(|t| t.source == track.source) {
            playlist.tracks.push(track);
        }
    }
    save(root, &playlist)
}

pub fn add_local(root: &Path, name: &str, path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("Audio file not found: {}", path.display());
    }
    let path = std::path::absolute(path)?;
    let title = path
        .file_stem()
        .context("Invalid audio filename")?
        .to_string_lossy()
        .into_owned();
    add_many(
        root,
        name,
        vec![Track {
            title,
            source: Source::Local(path),
        }],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_deduplicates_playlists() {
        let root = tempfile::tempdir().unwrap();
        assert!(create(root.path(), "../escape").is_err());
        set_active(root.path(), "Favorites").unwrap();
        let track = Track {
            title: "Song".into(),
            source: Source::Youtube("https://www.youtube.com/watch?v=abcdefghijk".into()),
        };
        add_many(root.path(), "Favorites", vec![track.clone(), track]).unwrap();
        assert_eq!(active(root.path()).unwrap(), "Favorites");
        assert_eq!(load(root.path(), "Favorites").unwrap().len(), 1);
        assert!(
            audio_dir(root.path(), "Favorites")
                .unwrap()
                .join("playlist.m3u8")
                .is_file()
        );
    }
}
