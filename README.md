# shellss

A terminal music player and multimedia downloader written in Rust. Search and play YouTube results, control Spotify Connect playback, browse your local library, and manage a queue with an animated terminal cat.

## Installation

### Linux and macOS binary releases

Download the archive matching your system and CPU from [GitHub Releases](https://github.com/Emmanuel200987/shellss/releases). Linux and macOS packages are built for x86_64 and aarch64. Check your architecture with `uname -m`. Linux packages target glibc 2.35 or newer and require the ALSA runtime. macOS packages target macOS 13 or newer. The macOS binaries are unsigned and unnotarized.

Extract each archive into a new directory. This example uses the Linux x86_64 archive

```sh
sha256sum -c shellss-v0.4.0-linux-x86_64.tar.gz.sha256
mkdir shellss-unpacked
tar -xzf shellss-v0.4.0-linux-x86_64.tar.gz -C shellss-unpacked
cd shellss-unpacked
sh install.sh
```

On macOS, choose `macos-aarch64` for Apple Silicon or `macos-x86_64` for Intel and verify the matching checksum with `shasum -a 256 -c ARCHIVE_NAME.sha256`. Linux ARM64 uses `linux-aarch64`. The installer uses the bundled binary without requiring Rust. Open a new terminal after installation. Use `sh install.sh --no-modify-path` to leave shell profiles unchanged.

Install yt-dlp, FFmpeg and Deno for YouTube search, playback and downloads. See [Download setup by operating system](#download-setup-by-operating-system). If macOS blocks an unsigned binary, review the download and build from source using the instructions below.

### Windows PowerShell

Use the native PowerShell installer on Windows 10 or 11. Install [Git](https://git-scm.com/download/win) and make sure `winget` is available through Windows App Installer.

```powershell
git clone https://github.com/Emmanuel200987/shellss.git
cd shellss
.\install.ps1 -InstallPrerequisites -InstallMediaTools
```

The optional flags install missing Rust, Visual Studio C++ Build Tools, yt-dlp, FFmpeg and Deno through winget. Visual Studio Build Tools can require administrator approval, a large download and a restart. If requested, restart Windows and rerun the installer. If Rust and the C++ tools are already installed, omit `-InstallPrerequisites`. Omit `-InstallMediaTools` for local playback only.

If PowerShell blocks the script, review it and run it in a process with a temporary execution policy

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -InstallPrerequisites -InstallMediaTools
```

The installer builds the release binary with Cargo and installs it in `%LOCALAPPDATA%\shellss\bin`. It creates `%USERPROFILE%\.config\shellss\config.toml` using your Windows Music and Documents folders if the configuration does not exist. Existing settings are preserved. The installer adds the binary directory to your user PATH. Use `-NoModifyPath` to skip this change or `-WhatIf` to preview the actions.

Open a new PowerShell window and run

```powershell
shellss
```

To update an existing installation, close shellss and run these commands inside the cloned repository

```powershell
git pull
.\install.ps1 -InstallMediaTools
```

If Windows still launches an older Cargo-installed copy, inspect the resolved commands with `Get-Command shellss -All` or run `& "$env:LOCALAPPDATA\shellss\bin\shellss.exe"` directly.

Press `/`, type a song name, press Enter to leave the search field, select a YouTube result and press Enter again. Press `d` to download it to the active playlist.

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

The installer builds a release binary from source when no bundled binary is present. It installs the binary in `~/.local/bin` and creates `~/.config/shellss/config.toml` if it does not already exist. It adds the binary directory to the appropriate Bash, Zsh or Fish startup configuration. Open a new terminal to apply the PATH change. To manage PATH yourself, run `sh install.sh --no-modify-path`. Use `sh install.sh --source` to force a source build. Existing configuration is preserved on reinstall. The installer does not install system packages or use sudo.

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
YouTube and Spotify results appear independently as each provider responds. Typing again cancels the previous search.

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
| d | Download selected YouTube audio or a direct audio URL into the active playlist |
| a | Add the selected item to the active playlist without downloading |
| l | Open the active playlist |
| Ctrl+C | Quit |

Downloaded audio is stored in the music directory. The library is scanned on startup and after downloads from the TUI. Restart shellss to pick up files added externally while the search field is empty. Local playback works offline. A configured audio URL uses its downloaded copy when available.

## Playlists and downloads

The default active playlist is `Downloads`. Create or select another playlist before downloading.

```sh
shellss playlist create "Favorites"
shellss playlist use "Favorites"
shellss playlist list
shellss playlist show "Favorites"
shellss playlist download "Favorites" "https://www.youtube.com/watch?v=VIDEO_ID"
```

In the TUI, search for a song, select a YouTube result and press `d`. shellss runs yt-dlp and FFmpeg in the background, converts the audio to MP3, and adds the local file to the active playlist. Press `l` to view it. A direct audio URL configured as a radio can also be downloaded when it has a supported file extension. Press `a` to save a reference without downloading. Press `q` to add an item to the temporary playback queue.

Audio files are stored under the configured music directory in `playlists/p-NAME/`. Each playlist also has a `playlist.m3u8` file in that folder. Playlist metadata and the active selection are stored under `.shellss/playlists/` within the music directory. Local audio remains playable offline. Downloads require network access, yt-dlp and FFmpeg. The TUI shows a downloading status and reports completion or failure.

Import a Spotify playlist after signing in with the updated permission

```sh
shellss spotify-login --client-id YOUR_CLIENT_ID
shellss playlist import "Favorites" "https://open.spotify.com/playlist/PLAYLIST_ID"
shellss playlist use "Favorites"
```

Import copies track references and titles into the local playlist. Spotify tracks play through Spotify Connect with Premium and an active device. Spotify's API does not provide downloadable audio and its [developer terms prohibit facilitating Spotify audio downloads](https://developer.spotify.com/documentation/web-api/reference/get-playlist). Unavailable items and non-track items are skipped. Reimporting merges references without duplicating identical sources. If you signed in with an earlier version, sign in again to grant `playlist-read-private`.

### Download setup by operating system

**Windows PowerShell**

```powershell
git pull
.\install.ps1 -InstallPrerequisites -InstallMediaTools
```

Run these commands inside the cloned shellss repository. Open a new PowerShell window after installing tools. Stop any running shellss process before reinstalling.

**Ubuntu / Debian / WSL**

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libasound2-dev ffmpeg pipx
pipx install 'yt-dlp[default]'
pipx ensurepath
```

Install a supported JavaScript runtime such as [Deno](https://docs.deno.com/runtime/getting_started/installation/), then reopen the shell. From the shellss repository, run `git pull && sh install.sh`.

**macOS**

```sh
xcode-select --install
brew install yt-dlp ffmpeg deno
git pull
sh install.sh
```

The last two commands run inside the shellss repository. Install Rust with [rustup](https://rust-lang.org/tools/install/) if Cargo is unavailable. On all systems, check `yt-dlp --version`, `ffmpeg -version` and `deno --version` if playback or downloads fail. Keep yt-dlp updated through its installation manager.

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
sh tests/package-unix-smoke.sh
```

On Windows, run `powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\install-windows-smoke.ps1`. The unit tests do not require credentials or an audio device. Installer smoke tests use a temporary home directory and simulated build tools.

## License

MIT. See [LICENSE](LICENSE).
