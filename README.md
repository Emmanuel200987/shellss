# shellss

A terminal music player and multimedia downloader written in Rust. Search and play YouTube results, control Spotify Connect playback, browse your local library, and manage a queue with an animated terminal cat.

## Installation

### Windows PowerShell

Install Rust, Git and the Visual Studio C++ Build Tools first. Install the playback tools with

```powershell
winget install --id yt-dlp.yt-dlp -e
winget install --id Gyan.FFmpeg -e
winget install --id DenoLand.Deno -e
```

Open a new PowerShell window, then run

```powershell
git clone https://github.com/Emmanuel200987/shellss.git
cd shellss
cargo install --path . --locked --force
shellss
```

If you already cloned the repository, run `git pull` inside it before reinstalling. Press `/`, type a song name, press Enter to leave the search field, select a YouTube result and press Enter again.

### Linux, macOS and WSL

Install Rust 1.85 or newer with Cargo and a system compiler. Linux and WSL also need `pkg-config` and ALSA development headers. On Debian or Ubuntu, install them with

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libasound2-dev
```

On macOS, install the Xcode Command Line Tools with `xcode-select --install`. WSL needs a working audio output, typically provided by WSLg.

Clone and install

```sh
git clone https://github.com/Emmanuel200987/shellss.git
cd shellss
sh install.sh
shellss
```

The installer builds a release binary, installs it in `~/.local/bin`, and creates `~/.config/shellss/config.toml` if it does not already exist. It adds the binary directory to the appropriate Bash, Zsh or Fish startup configuration. Open a new terminal to apply the PATH change. To manage PATH yourself, run `sh install.sh --no-modify-path`. Existing configuration is preserved on reinstall. The installer does not install system packages or use sudo.

Install `ffmpeg` for YouTube and radio playback and local video processing. YouTube search and playback use `yt-dlp`, which may also require a supported JavaScript runtime such as Deno. These tools are optional for local music playback.

## Usage

```sh
shellss
shellss library
shellss search "ambient"
shellss download audio "https://example.org/track.mp3"
shellss download video "https://example.org/video"
shellss download video "/path/to/video.mkv"
shellss --config /path/to/config.toml
```

The TUI filters local results as you type and debounces remote searches. Press `/` to search and `Enter` or `Esc` to leave the search field.

| Key | Action |
| --- | --- |
| Up / Down | Select an item |
| Enter | Play the selected item |
| Tab | Switch between results and queue |
| Space | Play or pause |
| n / p | Next / previous track |
| + / - | Adjust volume |
| r / s | Toggle repeat / shuffle |
| q | Add the selected playable item to the queue |
| d | Download a configured audio file or YouTube video |
| Ctrl+C | Quit |

Downloaded audio is stored in the music directory. The library is scanned on startup and after downloads from the TUI. Restart shellss to pick up files added externally while the search field is empty. Local playback works offline. A configured audio URL uses its downloaded copy when available.

## Configuration

See [config.example.toml](config.example.toml). Omitted settings use defaults. Paths beginning with `~/` are expanded. The theme supports black, red, green, yellow, blue, magenta, cyan, gray and white. Keys accept characters and names such as `space`, `tab`, `enter`, `esc` and `ctrl+c`. Navigation and Ctrl+C retain their built-in behavior. Avoid duplicate bindings.

To add a radio, replace the top-level `streams = []` with a table at the end of the file

```toml
[[streams]]
name = "My authorized radio"
url = "https://example.org/radio.mp3"
```

YouTube search works with yt-dlp without an API key. An optional YouTube Data API key can be used for search. Enable providers in `[catalog]`.

```sh
export YOUTUBE_API_KEY="..."
export SPOTIFY_CLIENT_ID="..."
export SPOTIFY_CLIENT_SECRET="..."
```

Keep credentials out of the repository. Spotify Client Credentials are for public metadata only. The CLI prints result links. API quotas, market restrictions and authentication errors can affect remote search. Local search remains available.

## Spotify playback

Spotify playback uses the official Spotify Connect API. It requires Spotify Premium, an eligible Spotify developer application and an active Spotify device. Open the Spotify app and start or pause a track on that device.

1. Create an app in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).
2. Add `http://127.0.0.1:8888/callback` as a redirect URI in the app settings.
3. Copy the app's Client ID and run

```sh
shellss spotify-login --client-id YOUR_CLIENT_ID
```

Open the URL printed by the command and authorize access. The session is saved under `~/.config/shellss/spotify-session.json` and refreshed automatically. Protect this file as a credential. If your app is in development mode, check the dashboard's user access requirements. You can set `SPOTIFY_DEVICE_ID` to target a specific Connect device.

Search again in the TUI and select a Spotify result to play it on the active device. Playback, volume, pause and resume are controlled through Spotify Connect.

## Architecture

```text
shellss/
├── Cargo.toml
├── Cargo.lock
├── config.example.toml
├── install.sh
├── src/
│   ├── main.rs
│   ├── model.rs
│   ├── config.rs
│   ├── audio.rs
│   ├── catalog.rs
│   ├── download.rs
│   ├── mascot.rs
│   ├── ui.rs
│   ├── youtube.rs
│   └── spotify.rs
└── tests/
    └── install-smoke.sh
```

`main` defines the CLI, `model` represents sources, and `config` loads settings. `audio` controls Rodio and decodes streams through FFmpeg. `catalog` scans the library and implements metadata adapters. `youtube` searches and resolves audio streams. `spotify` manages authorization and Connect commands. `download` handles direct audio and delegates video to yt-dlp or FFmpeg. `ui` handles interaction and `mascot` renders the cat.

## Technical and legal limits

YouTube playback resolves an audio stream through yt-dlp and decodes it with FFmpeg. Availability depends on YouTube and yt-dlp. Spotify playback runs on a Spotify Connect device. Premium accounts are required by the playback API. shellss cannot guarantee ad-free playback or remove ads embedded in a recording. Use services and content in accordance with their terms.

To add a playable provider, extend `Source` and connect its playback in `audio` and `ui`. The configured cache directory is reserved for future adapters. Downloaded audio currently lives in the music library.

Local formats include MP3, FLAC, WAV, Ogg/Vorbis and supported AAC/M4A files. Direct audio downloads require a supported URL extension and are limited to 512 MiB. Video downloads request the best available format through yt-dlp and may fail due to provider changes or access restrictions.

Download only content you own or have permission to use, in compliance with applicable law and service terms. shellss does not bypass access controls or DRM.

Integration references

- [YouTube Data API search](https://developers.google.com/youtube/v3/docs/search/list)
- [Spotify Client Credentials](https://developer.spotify.com/documentation/web-api/tutorials/client-credentials-flow)
- [Spotify Search](https://developer.spotify.com/documentation/web-api/reference/search)

## Development

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
sh tests/install-smoke.sh
```

The unit tests do not require credentials or an audio device. The installer smoke test uses a temporary home directory and simulated build tools.

## License

MIT. See [LICENSE](LICENSE).
