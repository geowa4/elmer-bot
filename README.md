# elmer-bot

A RAG-powered AI assistant that answers questions from your markdown documents. Runs entirely on local hardware using Ollama -- no cloud APIs required.

## How it works

1. **Ingest** your markdown docs into a persistent LanceDB vector store
2. **Query** via Discord bot, REST API, or CLI -- relevant chunks are retrieved and fed as context to a local LLM

## Quick start

```bash
# Pull models
ollama pull mistral:7b
ollama pull nomic-embed-text

# Ingest documents
cargo run -- ingest --path ./docs

# Query directly
cargo run -- query "What is Rust?"

# Or start the API server
cargo run -- api --port 3000

# Or start the Discord bot
DISCORD_TOKEN=your_token cargo run -- discord
```

## Interfaces

- **CLI** -- `elmer-bot query "your question"` for one-off answers
- **Discord** -- `/ask-elmer` slash command and @mention support
- **REST API** -- `POST /query` with `{"question": "..."}` body

## Requirements

- Rust toolchain
- [Ollama](https://ollama.com) running locally with an LLM and embedding model pulled
- `protoc` (protobuf compiler) for building LanceDB
- `DISCORD_TOKEN` env var (Discord bot only)
