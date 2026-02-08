use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// RAG-powered AI assistant with Discord and API interfaces
#[derive(Parser)]
#[command(name = "elmer-bot")]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    /// Verbosity level (-v, -vv, -vvv)
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Ollama server URL
    #[arg(long, global = true, default_value = "http://localhost:11434")]
    pub ollama_url: String,

    /// LLM model name
    #[arg(long, global = true, default_value = "ministral-3:8b")]
    pub model: String,

    /// Embedding model name
    #[arg(long, global = true, default_value = "nomic-embed-text-v2-moe")]
    pub embedding_model: String,

    /// Embedding model dimensions (auto-detected from Ollama if omitted)
    #[arg(long, global = true)]
    pub embedding_ndims: Option<usize>,

    /// Path to LanceDB database directory
    #[arg(long, global = true, default_value = "./data/lancedb")]
    pub db_path: String,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Start the Discord bot
    Discord(DiscordArgs),

    /// Start the REST API server
    Api(ApiArgs),

    /// Ingest documents into the vector store
    Ingest(IngestArgs),

    /// Query the knowledge base directly
    Query(QueryArgs),
}

#[derive(Args)]
pub struct DiscordArgs {
    /// Discord bot token (or set DISCORD_TOKEN env var)
    #[arg(long, env = "DISCORD_TOKEN")]
    pub token: String,
}

#[derive(Args)]
pub struct ApiArgs {
    /// Port to listen on
    #[arg(short, long, default_value_t = 3000)]
    pub port: u16,

    /// Host to bind to
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
}

#[derive(Args)]
pub struct IngestArgs {
    /// Path to documents directory
    #[arg(short, long, default_value = "./docs")]
    pub path: PathBuf,

    /// Chunk size in characters
    #[arg(long, default_value_t = 1000)]
    pub chunk_size: usize,
}

#[derive(Args)]
pub struct QueryArgs {
    /// The question to ask
    pub question: String,

    /// Number of context documents
    #[arg(short = 'k', long, default_value_t = 3)]
    pub top_k: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_parse_discord() {
        let cli = Cli::try_parse_from(["elmer-bot", "discord", "--token", "test-token"]).unwrap();
        match cli.command {
            Commands::Discord(args) => {
                assert_eq!(args.token, "test-token");
            }
            _ => panic!("Expected Discord command"),
        }
    }

    #[test]
    fn test_parse_api() {
        let cli = Cli::try_parse_from(["elmer-bot", "api", "--port", "8080", "--host", "0.0.0.0"])
            .unwrap();
        match cli.command {
            Commands::Api(args) => {
                assert_eq!(args.port, 8080);
                assert_eq!(args.host, "0.0.0.0");
            }
            _ => panic!("Expected Api command"),
        }
    }

    #[test]
    fn test_api_default_host_is_localhost() {
        let cli = Cli::try_parse_from(["elmer-bot", "api"]).unwrap();
        match cli.command {
            Commands::Api(args) => {
                assert_eq!(args.host, "127.0.0.1");
                assert_eq!(args.port, 3000);
            }
            _ => panic!("Expected Api command"),
        }
    }

    #[test]
    fn test_parse_ingest() {
        let cli = Cli::try_parse_from([
            "elmer-bot",
            "ingest",
            "--path",
            "./my-docs",
            "--chunk-size",
            "2000",
        ])
        .unwrap();
        match cli.command {
            Commands::Ingest(args) => {
                assert_eq!(args.path, PathBuf::from("./my-docs"));
                assert_eq!(args.chunk_size, 2000);
            }
            _ => panic!("Expected Ingest command"),
        }
    }

    #[test]
    fn test_parse_query() {
        let cli = Cli::try_parse_from(["elmer-bot", "query", "What is Rust?", "-k", "5"]).unwrap();
        match cli.command {
            Commands::Query(args) => {
                assert_eq!(args.question, "What is Rust?");
                assert_eq!(args.top_k, 5);
            }
            _ => panic!("Expected Query command"),
        }
    }

    #[test]
    fn test_global_defaults() {
        let cli = Cli::try_parse_from(["elmer-bot", "ingest"]).unwrap();
        assert_eq!(cli.ollama_url, "http://localhost:11434");
        assert_eq!(cli.model, "ministral-3:8b");
        assert_eq!(cli.embedding_model, "nomic-embed-text-v2-moe");
        assert_eq!(cli.db_path, "./data/lancedb");
        assert_eq!(cli.verbose, 0);
    }
}
