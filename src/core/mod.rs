mod config;
mod document;
mod files;
mod ollama;

pub use config::CoreConfig;
pub use document::Document;
pub use files::load_markdown_files;

use crate::guardrails::{self, REJECTION_MESSAGE};
use anyhow::{Context, Result};
use document::{arrow_schema, as_record_batch};
use ollama::detect_embedding_ndims;
use rig::{
    client::{CompletionClient, EmbeddingsClient},
    completion::Prompt,
    embeddings::EmbeddingsBuilder,
    providers::ollama as ollama_provider,
    vector_store::{VectorSearchRequest, VectorStoreIndex},
};
use rig_lancedb::{LanceDBFilter, LanceDbVectorIndex, SearchParams};
use std::{path::Path, sync::Arc};
use text_splitter::MarkdownSplitter;

const TABLE_NAME: &str = "documents";

/// Shared application core with RAG agent
pub struct AppCore {
    client: ollama_provider::Client,
    config: CoreConfig,
    embedding_ndims: usize,
    db: lancedb::Connection,
}

impl AppCore {
    pub async fn new(config: CoreConfig) -> Result<Self> {
        let client = ollama_provider::Client::builder()
            .api_key(rig::client::Nothing)
            .base_url(&config.ollama_url)
            .build()
            .context("Failed to build Ollama client")?;

        let embedding_ndims = match config.embedding_ndims {
            Some(n) => {
                tracing::info!("Using configured embedding dimensions: {}", n);
                n
            }
            None => {
                let n = detect_embedding_ndims(&config.ollama_url, &config.embedding_model).await?;
                tracing::info!(
                    "Auto-detected embedding dimensions for {}: {}",
                    config.embedding_model,
                    n
                );
                n
            }
        };

        let db = lancedb::connect(&config.db_path)
            .execute()
            .await
            .context("Failed to connect to LanceDB")?;

        Ok(Self {
            client,
            config,
            embedding_ndims,
            db,
        })
    }

    /// Ingest markdown files from a directory
    pub async fn ingest_documents(&self, docs_path: &Path) -> Result<usize> {
        let embedding_model = self
            .client
            .embedding_model_with_ndims(&self.config.embedding_model, self.embedding_ndims);

        let files = load_markdown_files(docs_path);
        let splitter = MarkdownSplitter::new(self.config.chunk_size);

        let mut documents: Vec<Document> = Vec::new();
        let mut doc_id = 0;

        for (path, content) in &files {
            for chunk in splitter.chunks(content) {
                documents.push(Document {
                    id: format!("{}:{}", path, doc_id),
                    content: chunk.to_string(),
                });
                doc_id += 1;
            }
        }

        let doc_count = documents.len();
        tracing::info!("Created {} chunks from markdown files", doc_count);

        let embeddings = EmbeddingsBuilder::new(embedding_model)
            .documents(documents)?
            .build()
            .await
            .context("Failed to build embeddings")?;

        let batch = as_record_batch(embeddings, self.embedding_ndims)
            .context("Failed to create Arrow RecordBatch")?;

        // Drop existing table if present, then create fresh
        let table_names: Vec<String> = self.db.table_names().execute().await?;
        if table_names.contains(&TABLE_NAME.to_string()) {
            self.db.drop_table(TABLE_NAME, &[]).await?;
        }

        let _table: lancedb::Table = self
            .db
            .create_table(
                TABLE_NAME,
                arrow_array::RecordBatchIterator::new(
                    vec![Ok(batch)],
                    Arc::new(arrow_schema(self.embedding_ndims)),
                ),
            )
            .execute()
            .await
            .context("Failed to create LanceDB table")?;

        Ok(doc_count)
    }

    /// Query the RAG system with input/output guardrails.
    ///
    /// Pipeline: input guardrail → RAG query → output guardrail.
    /// Off-topic questions or answers are rejected with a standard message.
    pub async fn query(&self, question: &str) -> Result<String> {
        if !guardrails::validate_input(&self.client, &self.config.llm_model, question).await? {
            tracing::warn!(question, "Input guardrail rejected off-topic question");
            return Ok(REJECTION_MESSAGE.to_string());
        }

        let answer = self.rag_query(question).await?;

        if !guardrails::validate_output(&self.client, &self.config.llm_model, question, &answer)
            .await?
        {
            tracing::warn!(
                question,
                answer,
                "Output guardrail rejected off-topic response"
            );
            return Ok(REJECTION_MESSAGE.to_string());
        }

        Ok(answer)
    }

    /// Run the RAG pipeline: open table → vector search → agent prompt.
    async fn rag_query(&self, question: &str) -> Result<String> {
        let table: lancedb::Table = self
            .db
            .open_table(TABLE_NAME)
            .execute()
            .await
            .context("No documents ingested. Run 'ingest' first.")?;

        let embedding_model = self
            .client
            .embedding_model_with_ndims(&self.config.embedding_model, self.embedding_ndims);

        let index = LanceDbVectorIndex::new(table, embedding_model, "id", SearchParams::default())
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create vector index: {}", e))?;

        let prefixed_query = format!("search_query: {}", question);
        let search_req = VectorSearchRequest::<LanceDBFilter>::builder()
            .query(prefixed_query)
            .samples(self.config.top_k as u64)
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to build vector search request: {}", e))?;

        let results = index
            .top_n::<Document>(search_req)
            .await
            .map_err(|e| anyhow::anyhow!("Vector search failed: {}", e))?;

        let mut agent_builder = self.client.agent(&self.config.llm_model).preamble(
            "You are a helpful assistant named Elmer. Answer questions based \
                 on the provided context from the user's documents. If the context \
                 doesn't contain relevant information, say so honestly. Be concise \
                 and accurate.",
        );

        for (_score, _id, doc) in &results {
            agent_builder = agent_builder.context(&doc.content);
        }

        let agent = agent_builder.build();

        let response: String = agent
            .prompt(question)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to get response from agent: {}", e))?;

        Ok(response)
    }
}
