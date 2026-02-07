# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build & Development Commands

```bash
cargo build          # Build the project
cargo check          # Type-check without building
cargo test           # Run all tests
cargo test <name>    # Run a single test by name
cargo clippy         # Lint
cargo fmt            # Format code
```

## Architecture

elmer-bot is a RAG-powered AI Discord bot using Ollama for local LLM inference. The design spec is in `spec.md`.

**Layered architecture with a shared core:**
- **`AppCore`** — Central struct holding the Rig agent, Ollama client, in-memory vector store, and document ingestion pipeline. Wrapped in `Arc` for sharing across interfaces.
- **Three interface layers** consume AppCore: Discord bot (Poise), REST API (Axum), and direct CLI queries.
- **CLI (Clap)** dispatches subcommands: `discord`, `api`, `ingest`, `query`.

**Key patterns:**
- `anyhow::Result` for application errors, `thiserror` for library-style errors (e.g., API error types).
- Async throughout via Tokio. Discord responses use `ctx.defer()` to handle slow LLM inference.
- Documents are chunked with `text-splitter` (markdown-aware), embedded via Ollama, stored in Rig's `InMemoryVectorStore`.

**Runtime dependency:** Requires Ollama running at `localhost:11434` with models pulled (e.g., `mistral:7b` and `nomic-embed-text`). The Discord bot requires `DISCORD_TOKEN` env var.
