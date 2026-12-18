# shellss

A terminal music player and multimedia downloader written in Rust. Browse your local library, play authorized radio streams, search music catalogs, and manage a playback queue with an animated terminal cat.

## Installation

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

Install `ffmpeg` for radio playback and local video processing. URL video downloads also require `yt-dlp`. These tools are optional for local music playback.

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

YouTube and Spotify metadata searches require credentials in the environment and must be enabled in `[catalog]`.

```sh
export YOUTUBE_API_KEY="..."
export SPOTIFY_CLIENT_ID="..."
export SPOTIFY_CLIENT_SECRET="..."
```

Keep credentials out of the repository. Spotify uses the Client Credentials flow for public metadata. The CLI prints result links. API quotas, market restrictions and authentication errors can affect remote search. Local search remains available.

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
│   └── ui.rs
└── tests/
    └── install-smoke.sh
```

`main` defines the CLI, `model` represents sources, and `config` loads settings. `audio` controls Rodio and decodes radio streams through FFmpeg. `catalog` scans the library and implements metadata adapters. `download` handles direct audio and delegates video to yt-dlp or FFmpeg. `ui` handles interaction and `mascot` renders the cat.

## Technical and legal limits

YouTube and Spotify catalog adapters return metadata and links. Full Spotify playback and DRM decryption are not implemented. To add a playable provider, extend `Source` and connect its playback in `audio` and `ui`. The configured cache directory is reserved for future adapters. Downloaded audio currently lives in the music library.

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
