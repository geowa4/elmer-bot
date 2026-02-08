mod api;
mod cli;
mod core;
mod discord;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands};
use core::{AppCore, CoreConfig};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let cli = Cli::parse();

    let log_level = match cli.verbose {
        0 => "warn,elmer_bot=info",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };

    tracing_subscriber::fmt().with_env_filter(log_level).init();

    let config = CoreConfig {
        llm_model: cli.model.clone(),
        embedding_model: cli.embedding_model.clone(),
        embedding_ndims: cli.embedding_ndims,
        ollama_url: cli.ollama_url.clone(),
        db_path: cli.db_path.clone(),
        ..Default::default()
    };

    match cli.command {
        Commands::Discord(args) => {
            let core = Arc::new(AppCore::new(config).await?);

            tracing::info!("Starting Discord bot...");
            discord::run_discord_bot(args.token, core).await?;
        }

        Commands::Api(args) => {
            let core = Arc::new(AppCore::new(config).await?);

            api::run_api_server(args.host, args.port, core).await?;
        }

        Commands::Ingest(args) => {
            let config = CoreConfig {
                chunk_size: args.chunk_size,
                ..config
            };
            let core = AppCore::new(config).await?;

            tracing::info!("Ingesting documents from {:?}", args.path);
            let count = core.ingest_documents(&args.path).await?;
            println!("Successfully indexed {} document chunks", count);
        }

        Commands::Query(args) => {
            let config = CoreConfig {
                top_k: args.top_k,
                ..config
            };
            let core = AppCore::new(config).await?;

            let response = core.query(&args.question).await?;
            println!("\n{}\n", response);
        }
    }

    Ok(())
}
