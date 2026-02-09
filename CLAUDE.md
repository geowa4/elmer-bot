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

Building requires `protoc` (protobuf compiler) installed for the LanceDB dependency.

## Architecture

elmer-bot is a RAG-powered AI assistant using Ollama for local LLM inference. It ingests markdown documents, embeds them into a persistent LanceDB vector store, and answers questions grounded in retrieved context.

**Data flow:** `ingest` must be run first to populate LanceDB on disk (`./data/lancedb`). Then `query`, `discord`, and `api` read from that store — they do not re-ingest.

**Layered architecture with a shared core:**
- **`AppCore`** (`src/core.rs`) — Central struct holding the Ollama client, LanceDB connection, and embedding config. Exposes `ingest_documents()` and `query()`. Wrapped in `Arc` for sharing across interfaces.
- **Three interface layers** consume AppCore independently:
  - `src/discord.rs` — Poise-based Discord bot with `/ask-elmer` slash command and @mention handling
  - `src/api.rs` — Axum REST API with `POST /query` endpoint (`{"question": "..."} -> {"answer": "..."}`)
  - CLI query — direct `query` subcommand in `main.rs`
- **`src/cli.rs`** — Clap derive-based CLI with global args (`--db-path`, `--model`, `--embedding-model`, `--ollama-url`) and subcommands: `discord`, `api`, `ingest`, `query`

**RAG pipeline in `AppCore`:**
1. Documents are chunked with `text-splitter` (markdown-aware), embedded via Ollama using `rig-core`'s `EmbeddingsBuilder`
2. Embeddings are stored as Arrow `RecordBatch` (columns: `id` Utf8, `content` Utf8, `embedding` FixedSizeList\<Float64\>) in LanceDB
3. Queries use `rig-lancedb`'s `LanceDbVectorIndex` with `VectorSearchRequest<LanceDBFilter>` for vector search, then feed top-k results as context into a Rig agent

**Key patterns:**
- `anyhow::Result` for application errors, `thiserror` for API error types
- Embedding dimensions are auto-detected from Ollama's `/api/show` endpoint, or manually set via `--embedding-ndims`
- Document embeddings use `"search_document: "` prefix; queries use `"search_query: "` prefix (nomic-embed-text convention)
- Discord string truncation uses `.chars().take(N)` to avoid panicking on multi-byte UTF-8
- Logging: default filter is `warn,elmer_bot=info` (set in `main.rs`); `-v` = `info`, `-vv` = `debug`, `-vvv` = `trace`

**Input/output guardrails (`src/guardrails.rs`):**
- Pipeline: input guardrail → RAG query → output guardrail, enforced in `AppCore::query()`
- Uses rig extractors with `JsonSchema`-derived structs (`InputValidation`, `OutputValidation`) for structured LLM output
- Allowed topics: amateur radio, physics, and general science (generous — tangentially related topics pass)
- Rejection returns `"I'm sorry. I don't know how to answer that question."` and logs at `warn`
- Fail-closed: extractor errors are treated as off-topic (rejects rather than passes through)
- Always on across all interfaces (CLI, API, Discord) — no flag to disable
- Uses the same model as the main query (`--model`)

**Discord mention detection (`src/discord.rs`):**
- Users typically @mention the bot's **role** (`<@&ROLE_ID>`), not the bot user (`<@USER_ID>`)
- Mention detection checks three sources: `message.mentions` vec, content string patterns (`<@ID>`, `<@!ID>`), and role mentions via guild member cache lookup
- `mention_as_prefix` is explicitly `false` — poise does not consume mentions as prefix commands
- `extract_question` strips user mention patterns (`<@ID>`, `<@!ID>`) and role mention patterns (`<@&ROLE_ID>`) from content

**Runtime dependency:** Requires Ollama running at `localhost:11434` with models pulled. The Discord bot requires `DISCORD_TOKEN` env var (supports `.env` via dotenvy).

## Security Notes

**Known trade-offs (by design):**
- **Prompt injection:** User questions and ingested documents flow into the LLM agent as context. No sanitization can fully prevent prompt injection against an LLM. The preamble provides soft guardrails. For higher assurance, consider output filtering or a separate validation LLM.
- **CORS:** `CorsLayer::permissive()` is used since the API is intended for local use. For production, replace with an explicit allow-list.
- **API authentication:** None implemented. Acceptable for localhost-only usage (the default). Would need auth if exposed.
- **Rate limiting:** Not implemented. Consider `tower_governor` if the API is exposed.

**Hardening applied:**
- API binds to `127.0.0.1` by default (use `--host 0.0.0.0` to override)
- Error messages returned to users are generic; internal details are logged server-side only
- API enforces a 10,000 character question limit
- Embedding dimension auto-detection validates bounds (1..=10,000)
- Ollama HTTP requests have a 30-second timeout
- `cargo deny check` runs in the stop hook for dependency vulnerability and license scanning
