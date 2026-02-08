# elmer-bot

A RAG-powered AI assistant that answers questions from your markdown documents. Runs entirely on local hardware using Ollama -- no cloud APIs required.

## How it works

1. **Ingest** your markdown docs into a persistent LanceDB vector store
2. **Query** via Discord bot, REST API, or CLI -- relevant chunks are retrieved and fed as context to a local LLM

## Quick start

```bash
# Pull default models
ollama pull ministral-3:8b          # LLM for answering
ollama pull nomic-embed-text-v2-moe # embeddings

# Ingest documents
cargo run -- ingest --path ./docs

# Query directly
cargo run -- query "What is Rust?"

# Or start the API server
cargo run -- api --port 3000

# Or start the Discord bot
DISCORD_TOKEN=your_token cargo run -- discord
```

Models are configurable via `--model` and `--embedding-model` flags. Embedding dimensions are auto-detected from Ollama.

## Interfaces

- **CLI** -- `elmer-bot query "your question"` for one-off answers
- **Discord** -- `/ask-elmer` slash command and @mention support
- **REST API** -- `POST /query` with `{"question": "..."}` body

## Requirements

- Rust toolchain
- [Ollama](https://ollama.com) running locally
- `protoc` (protobuf compiler) for building LanceDB
- `DISCORD_TOKEN` env var or `.env` file (Discord bot only)
