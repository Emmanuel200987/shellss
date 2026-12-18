use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::{RngCore, rngs::OsRng};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Mutex,
};

const REDIRECT: &str = "http://127.0.0.1:8888/callback";
static TOKEN_LOCK: Mutex<()> = Mutex::const_new(());

#[derive(Deserialize, Serialize)]
struct Session {
    client_id: String,
    access_token: String,
    refresh_token: String,
    expires_at: u64,
}

fn path() -> PathBuf {
    crate::config::default_path().with_file_name("spotify-session.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn random_string() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn save(session: &Session) -> Result<()> {
    let path = path();
    let parent = path.parent().context("Invalid session path")?;
    std::fs::create_dir_all(parent)?;
    let temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(temp.as_file(), session)?;
    temp.as_file().sync_all()?;
    temp.persist(&path)
        .context("Could not save Spotify session")?;
    Ok(())
}

async fn exchange(client: &Client, form: &[(&str, &str)]) -> Result<Value> {
    let response = client
        .post("https://accounts.spotify.com/api/token")
        .form(form)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Spotify token connection failed"))?;
    let status = response.status();
    if !status.is_success() {
        bail!("Spotify authorization failed ({status}). Run shellss spotify-login again");
    }
    response
        .json()
        .await
        .context("Invalid Spotify token response")
}

fn session_from(data: &Value, client_id: String, old_refresh: Option<String>) -> Result<Session> {
    Ok(Session {
        client_id,
        access_token: data["access_token"]
            .as_str()
            .context("Missing access token")?
            .into(),
        refresh_token: data["refresh_token"]
            .as_str()
            .map(str::to_owned)
            .or(old_refresh)
            .context("Missing refresh token")?,
        expires_at: now() + data["expires_in"].as_u64().unwrap_or(3600),
    })
}

fn client() -> Result<Client> {
    Ok(Client::builder().timeout(Duration::from_secs(20)).build()?)
}

pub async fn login(client_id: String) -> Result<()> {
    if client_id.trim().is_empty() {
        bail!("A Spotify application client ID is required");
    }
    let listener = TcpListener::bind("127.0.0.1:8888")
        .await
        .context("Could not listen on 127.0.0.1:8888")?;
    let verifier = random_string();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_string();
    let mut url = Url::parse("https://accounts.spotify.com/authorize")?;
    url.query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT)
        .append_pair(
            "scope",
            "user-read-playback-state user-modify-playback-state playlist-read-private",
        )
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge)
        .append_pair("state", &state);
    println!("Open this URL in your browser to authorize Spotify:\n{url}");
    let code = tokio::time::timeout(Duration::from_secs(180), async {
        loop {
            let (mut socket, _) = listener.accept().await?;
            let mut request = Vec::new();
            let read = tokio::time::timeout(Duration::from_secs(5), async {
                let mut buf = [0_u8; 1024];
                while request.len() < 8192 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let count = socket.read(&mut buf).await?;
                    if count == 0 { break; }
                    request.extend_from_slice(&buf[..count]);
                }
                Ok::<_, std::io::Error>(())
            }).await;
            if !matches!(read, Ok(Ok(()))) { continue; }
            let request = String::from_utf8_lossy(&request);
            let target = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("");
            let parsed = Url::parse(&format!("http://127.0.0.1:8888{target}"));
            let pairs: Vec<_> = parsed.as_ref().ok().filter(|u| u.path() == "/callback")
                .into_iter().flat_map(|u| u.query_pairs()).collect();
            let value = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.to_string());
            let valid = value("state").as_deref() == Some(&state);
            let code = if valid { value("code") } else { None };
            let reply = if code.is_some() { "Authorization received. You may close this window." } else { "Authorization failed or invalid request." };
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
            let _ = socket.write_all(response.as_bytes()).await;
            if valid && value("error").is_some() { bail!("Spotify authorization was denied"); }
            if let Some(code) = code { return Ok::<_, anyhow::Error>(code); }
        }
    }).await.context("Spotify login timed out")??;
    let data = exchange(
        &client()?,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("client_id", &client_id),
            ("code_verifier", &verifier),
        ],
    )
    .await?;
    save(&session_from(&data, client_id, None)?)?;
    println!("Spotify session saved.");
    Ok(())
}

pub async fn access_token() -> Result<String> {
    let _guard = TOKEN_LOCK.lock().await;
    let bytes = std::fs::read(path())
        .context("Run shellss spotify-login --client-id YOUR_CLIENT_ID first")?;
    let session: Session = serde_json::from_slice(&bytes).context("Invalid Spotify session")?;
    if session.expires_at > now() + 60 {
        return Ok(session.access_token);
    }
    let data = exchange(
        &client()?,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &session.refresh_token),
            ("client_id", &session.client_id),
        ],
    )
    .await?;
    let session = session_from(&data, session.client_id, Some(session.refresh_token))?;
    save(&session)?;
    Ok(session.access_token)
}

pub fn logged_in() -> bool {
    path().is_file()
}

pub fn track_uri(input: &str) -> Result<String> {
    let id = if let Some(id) = input.strip_prefix("spotify:track:") {
        id.to_owned()
    } else {
        let url = Url::parse(input).context("Invalid Spotify track URL")?;
        if url.host_str() != Some("open.spotify.com") {
            bail!("Invalid Spotify host");
        }
        let parts: Vec<_> = url
            .path_segments()
            .context("Invalid Spotify path")?
            .collect();
        if parts.len() != 2 || parts[0] != "track" {
            bail!("Expected a Spotify track URL");
        }
        parts[1].to_owned()
    };
    if id.len() != 22 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("Invalid Spotify track ID");
    }
    Ok(format!("spotify:track:{id}"))
}

fn playlist_id(input: &str) -> Result<String> {
    let id = if let Some(id) = input.strip_prefix("spotify:playlist:") {
        id.to_owned()
    } else {
        let url = Url::parse(input).context("Invalid Spotify playlist URL")?;
        if url.host_str() != Some("open.spotify.com") {
            bail!("Invalid Spotify host");
        }
        let parts: Vec<_> = url
            .path_segments()
            .context("Invalid Spotify path")?
            .collect();
        if parts.len() != 2 || parts[0] != "playlist" {
            bail!("Expected a Spotify playlist URL");
        }
        parts[1].to_owned()
    };
    if id.len() != 22 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("Invalid Spotify playlist ID");
    }
    Ok(id)
}

pub async fn playlist_tracks(input: &str) -> Result<Vec<crate::model::Track>> {
    use crate::model::{Source, Track};
    let id = playlist_id(input)?;
    let token = access_token().await?;
    let http = client()?;
    let mut tracks = Vec::new();
    let mut offset = 0_usize;
    loop {
        let response = http
            .get(format!("https://api.spotify.com/v1/playlists/{id}/items"))
            .bearer_auth(&token)
            .query(&[("limit", 50), ("offset", offset)])
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("Spotify connection error"))?;
        let status = response.status();
        if !status.is_success() {
            bail!(
                "Spotify playlist request failed ({status}). Sign in again to grant playlist access"
            );
        }
        let page: Value = response
            .json()
            .await
            .context("Invalid Spotify playlist response")?;
        let items = page["items"].as_array().context("Missing playlist items")?;
        if items.is_empty() {
            break;
        }
        for entry in items {
            let item = if entry["item"].is_null() {
                &entry["track"]
            } else {
                &entry["item"]
            };
            if item["type"].as_str().is_some_and(|kind| kind != "track") {
                continue;
            }
            let Some(name) = item["name"].as_str() else {
                continue;
            };
            let Some(url) = item["external_urls"]["spotify"].as_str() else {
                continue;
            };
            if track_uri(url).is_err() {
                continue;
            }
            let artists = item["artists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            tracks.push(Track {
                title: format!("{name} — {artists}"),
                source: Source::Spotify(url.into()),
            });
        }
        offset += items.len();
        if page["next"].is_null() {
            break;
        }
        if offset >= 100_000 {
            bail!("Playlist exceeds the 100,000 item safety limit");
        }
    }
    Ok(tracks)
}

pub enum Command {
    Play(String),
    Pause,
    Resume,
    Volume(u8),
    Poll,
}

pub struct Playback {
    pub playing: bool,
    pub uri: Option<String>,
}

pub async fn execute(command: Command) -> Result<Option<Playback>> {
    let token = access_token().await?;
    let http = client()?;
    let base = "https://api.spotify.com/v1/me/player";
    let polling = matches!(command, Command::Poll);
    let request = match command {
        Command::Play(url) => {
            let uri = track_uri(&url)?;
            let mut request = http
                .put(format!("{base}/play"))
                .json(&json!({ "uris": [uri] }));
            if let Ok(device) = std::env::var("SPOTIFY_DEVICE_ID") {
                request = request.query(&[("device_id", device)]);
            }
            request
        }
        Command::Pause => http.put(format!("{base}/pause")),
        Command::Resume => http.put(format!("{base}/play")),
        Command::Volume(volume) => http
            .put(format!("{base}/volume"))
            .query(&[("volume_percent", volume.min(100))]),
        Command::Poll => http.get(base),
    };
    let response = request
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Spotify connection error"))?;
    let status = response.status();
    if !status.is_success() {
        bail!(
            "Spotify returned {status}. Premium, a valid login and an active Spotify device are required"
        );
    }
    if status == reqwest::StatusCode::NO_CONTENT || !polling {
        return Ok(None);
    }
    let data: Value = response
        .json()
        .await
        .context("Invalid Spotify playback response")?;
    Ok(Some(Playback {
        playing: data["is_playing"].as_bool().unwrap_or(false),
        uri: data["item"]["uri"].as_str().map(str::to_owned),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_track_urls() {
        let id = "0123456789abcdefghijkl";
        assert_eq!(
            track_uri(&format!("https://open.spotify.com/track/{id}?si=abc")).unwrap(),
            format!("spotify:track:{id}")
        );
        assert!(track_uri("https://example.org/track/123").is_err());
        assert_eq!(
            playlist_id("spotify:playlist:0123456789abcdefghijkl").unwrap(),
            id
        );
        assert!(playlist_id("https://example.org/playlist/0123456789abcdefghijkl").is_err());
    }
}
