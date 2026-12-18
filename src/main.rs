mod audio;
mod catalog;
mod config;
mod download;
mod mascot;
mod model;
mod playlist;
mod spotify;
mod ui;
mod youtube;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Terminal multimedia player")]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    Search {
        query: String,
    },
    Library,
    Playlist {
        #[command(subcommand)]
        command: PlaylistCommand,
    },
    SpotifyLogin {
        #[arg(long)]
        client_id: String,
    },
    Download {
        #[command(subcommand)]
        kind: Download,
    },
}

#[derive(Subcommand)]
enum PlaylistCommand {
    Create { name: String },
    Use { name: String },
    List,
    Show { name: String },
    Import { name: String, spotify_url: String },
    Download { name: String, youtube_url: String },
}

#[derive(Subcommand)]
enum Download {
    Audio { url: String },
    Video { input: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = config::Config::load(&cli.config.unwrap_or_else(config::default_path))?;
    config.create_dirs()?;
    match cli.command {
        None => ui::run(config).await?,
        Some(Command::SpotifyLogin { client_id }) => spotify::login(client_id).await?,
        Some(Command::Playlist { command }) => {
            let root = &config.paths.music;
            match command {
                PlaylistCommand::Create { name } => playlist::create(root, &name)?,
                PlaylistCommand::Use { name } => playlist::set_active(root, &name)?,
                PlaylistCommand::List => {
                    for name in playlist::list(root)? {
                        println!("{name}");
                    }
                    println!("Active: {}", playlist::active(root)?);
                }
                PlaylistCommand::Show { name } => {
                    for track in playlist::load(root, &name)? {
                        let location = match &track.source {
                            model::Source::Local(path) => path.display().to_string(),
                            model::Source::Stream(url)
                            | model::Source::Youtube(url)
                            | model::Source::Spotify(url) => url.clone(),
                        };
                        println!("[{}] {}\n  {}", track.kind(), track.title, location);
                    }
                }
                PlaylistCommand::Import { name, spotify_url } => {
                    let tracks = spotify::playlist_tracks(&spotify_url).await?;
                    let count = tracks.len();
                    playlist::add_many(root, &name, tracks)?;
                    println!("Imported {count} Spotify track references into {name}");
                }
                PlaylistCommand::Download { name, youtube_url } => {
                    let path =
                        youtube::download_audio(&youtube_url, &playlist::audio_dir(root, &name)?)
                            .await?;
                    playlist::add_local(root, &name, &path)?;
                    println!("Saved: {}", path.display());
                }
            }
        }
        Some(Command::Library) => {
            for track in catalog::library(&config.paths.music, "") {
                println!("{}", track.title);
            }
        }
        Some(Command::Search { query }) => {
            let (tracks, errors) = catalog::search(config, query).await;
            for track in tracks {
                let location = match &track.source {
                    model::Source::Local(path) => path.display().to_string(),
                    model::Source::Stream(url)
                    | model::Source::Youtube(url)
                    | model::Source::Spotify(url) => url.clone(),
                };
                println!("[{}] {}\n  {}", track.kind(), track.title, location);
            }
            for error in errors {
                eprintln!("{error}");
            }
        }
        Some(Command::Download { kind }) => {
            let path = match kind {
                Download::Audio { url } => download::audio(&url, &config.paths.music).await?,
                Download::Video { input } => download::video(&input, &config.paths.videos).await?,
            };
            println!("{}", path.display());
        }
    }
    Ok(())
}
