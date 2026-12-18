mod audio;
mod catalog;
mod config;
mod download;
mod mascot;
mod model;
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
