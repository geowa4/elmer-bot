# elmer-bot

A RAG-powered AI Discord bot built with Rig, Poise, and Axum, designed to run locally on consumer hardware using Ollama for LLM inference. Elmer ingests markdown documents, chunks and embeds them into an in-memory vector store, and answers questions grounded in the retrieved context through Discord slash commands, @mentions, a REST API, or direct CLI queries.

The project uses a shared `AppCore` that manages the Rig agent, vector store, and document ingestion pipeline, exposed through three interface layers. It targets systems with 8-16GB RAM using models like Mistral 7B with nomic-embed-text embeddings, and requires a running Ollama instance at `localhost:11434`.
