use crate::guardrails::{self, REJECTION_MESSAGE};
use anyhow::{Context, Result};
use arrow_array::{types::Float64Type, ArrayRef, FixedSizeListArray, RecordBatch, StringArray};
use lancedb::arrow::arrow_schema::{DataType, Field, Fields, Schema};
use rig::{
    client::{CompletionClient, EmbeddingsClient},
    completion::Prompt,
    embeddings::{embed::EmbedError, Embedding, EmbeddingsBuilder, TextEmbedder},
    providers::ollama,
    vector_store::{VectorSearchRequest, VectorStoreIndex},
    Embed, OneOrMany,
};
use rig_lancedb::{LanceDBFilter, LanceDbVectorIndex, SearchParams};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::Path, sync::Arc, time::Duration};
use text_splitter::MarkdownSplitter;
use walkdir::WalkDir;

const TABLE_NAME: &str = "documents";

/// Document structure for embedding and retrieval
#[derive(Embed, Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct Document {
    pub id: String,
    #[embed(embed_with = "embed_with_doc_prefix")]
    pub content: String,
}

fn embed_with_doc_prefix(embedder: &mut TextEmbedder, content: String) -> Result<(), EmbedError> {
    embedder.embed(format!("search_document: {}", content));
    Ok(())
}

/// Configuration for the RAG system
#[derive(Clone)]
pub struct CoreConfig {
    pub llm_model: String,
    pub embedding_model: String,
    pub embedding_ndims: Option<usize>,
    pub ollama_url: String,
    pub chunk_size: usize,
    pub top_k: usize,
    pub db_path: String,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            llm_model: "ministral-3:8b".to_string(),
            embedding_model: "nomic-embed-text-v2-moe".to_string(),
            embedding_ndims: None,
            ollama_url: "http://localhost:11434".to_string(),
            chunk_size: 1000,
            top_k: 3,
            db_path: "./data/lancedb".to_string(),
        }
    }
}

/// Arrow schema for the documents table
fn arrow_schema(dims: usize) -> Schema {
    Schema::new(Fields::from(vec![
        Field::new("id", DataType::Utf8, false),
        Field::new("content", DataType::Utf8, false),
        Field::new(
            "embedding",
            DataType::FixedSizeList(
                Arc::new(Field::new("item", DataType::Float64, true)),
                dims as i32,
            ),
            false,
        ),
    ]))
}

/// Convert embedded documents to an Arrow RecordBatch
fn as_record_batch(
    records: Vec<(Document, OneOrMany<Embedding>)>,
    dims: usize,
) -> Result<RecordBatch, lancedb::arrow::arrow_schema::ArrowError> {
    let id = StringArray::from_iter_values(records.iter().map(|(doc, _)| doc.id.as_str()));
    let content =
        StringArray::from_iter_values(records.iter().map(|(doc, _)| doc.content.as_str()));

    let embedding = FixedSizeListArray::from_iter_primitive::<Float64Type, _, _>(
        records
            .into_iter()
            .map(|(_, embeddings)| {
                Some(
                    embeddings
                        .first()
                        .vec
                        .into_iter()
                        .map(Some)
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
        dims as i32,
    );

    RecordBatch::try_from_iter(vec![
        ("id", Arc::new(id) as ArrayRef),
        ("content", Arc::new(content) as ArrayRef),
        ("embedding", Arc::new(embedding) as ArrayRef),
    ])
}

/// Shared application core with RAG agent
pub struct AppCore {
    client: ollama::Client,
    config: CoreConfig,
    embedding_ndims: usize,
    db: lancedb::Connection,
}

impl AppCore {
    pub async fn new(config: CoreConfig) -> Result<Self> {
        let client = ollama::Client::builder()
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

/// Query the Ollama `/api/show` endpoint and extract the embedding dimensions.
async fn detect_embedding_ndims(ollama_url: &str, model: &str) -> Result<usize> {
    let url = format!("{}/api/show", ollama_url.trim_end_matches('/'));
    let body = serde_json::json!({ "name": model });

    let resp = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("Failed to build HTTP client")?
        .post(&url)
        .json(&body)
        .send()
        .await
        .context("Failed to query Ollama /api/show")?;

    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("Ollama /api/show returned {} for model '{}'", status, model);
    }

    let json: Value = resp
        .json()
        .await
        .context("Failed to parse /api/show response")?;

    let model_info = json
        .get("model_info")
        .context("Response missing 'model_info' field — is Ollama up to date?")?;

    parse_embedding_ndims(model_info).context(format!(
        "No embedding_length found in model_info for '{}'. Is this an embedding model?",
        model
    ))
}

/// Extract embedding dimensions from the `model_info` object returned by `/api/show`.
///
/// Returns `None` if no embedding_length key is found or the value is outside
/// the valid range (1..=10_000).
fn parse_embedding_ndims(model_info: &Value) -> Option<usize> {
    let obj = model_info.as_object()?;
    for (key, value) in obj {
        if key.ends_with(".embedding_length") {
            let dims = value.as_u64().map(|v| v as usize)?;
            if (1..=10_000).contains(&dims) {
                return Some(dims);
            }
            return None;
        }
    }
    None
}

/// Load all markdown files from a directory recursively
pub fn load_markdown_files(dir: &Path) -> Vec<(String, String)> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|ext| ext == "md" || ext == "markdown")
        })
        .filter_map(|entry| {
            std::fs::read_to_string(entry.path())
                .ok()
                .map(|content| (entry.path().display().to_string(), content))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_core_config_default() {
        let config = CoreConfig::default();
        assert_eq!(config.llm_model, "ministral-3:8b");
        assert_eq!(config.embedding_model, "nomic-embed-text-v2-moe");
        assert_eq!(config.embedding_ndims, None);
        assert_eq!(config.ollama_url, "http://localhost:11434");
        assert_eq!(config.chunk_size, 1000);
        assert_eq!(config.top_k, 3);
        assert_eq!(config.db_path, "./data/lancedb");
    }

    #[test]
    fn test_parse_embedding_ndims_found() {
        let model_info = serde_json::json!({
            "nomic-bert.embedding_length": 768,
            "nomic-bert.block_count": 12
        });
        assert_eq!(parse_embedding_ndims(&model_info), Some(768));
    }

    #[test]
    fn test_parse_embedding_ndims_missing() {
        let model_info = serde_json::json!({
            "general.architecture": "llama",
            "llama.block_count": 32
        });
        assert_eq!(parse_embedding_ndims(&model_info), None);
    }

    #[test]
    fn test_parse_embedding_ndims_not_object() {
        let model_info = serde_json::json!("not an object");
        assert_eq!(parse_embedding_ndims(&model_info), None);
    }

    #[test]
    fn test_parse_embedding_ndims_zero() {
        let model_info = serde_json::json!({
            "nomic-bert.embedding_length": 0
        });
        assert_eq!(parse_embedding_ndims(&model_info), None);
    }

    #[test]
    fn test_parse_embedding_ndims_too_large() {
        let model_info = serde_json::json!({
            "nomic-bert.embedding_length": 100_000
        });
        assert_eq!(parse_embedding_ndims(&model_info), None);
    }

    #[test]
    fn test_load_markdown_files() {
        let dir = tempfile::tempdir().unwrap();
        let md_path = dir.path().join("test.md");
        fs::write(&md_path, "# Hello\n\nWorld").unwrap();

        let txt_path = dir.path().join("ignore.txt");
        fs::write(&txt_path, "not markdown").unwrap();

        let sub_dir = dir.path().join("sub");
        fs::create_dir(&sub_dir).unwrap();
        let nested_md = sub_dir.join("nested.markdown");
        fs::write(&nested_md, "# Nested\n\nContent").unwrap();

        let files = load_markdown_files(dir.path());
        assert_eq!(files.len(), 2);

        let contents: Vec<&str> = files.iter().map(|(_, c)| c.as_str()).collect();
        assert!(contents.contains(&"# Hello\n\nWorld"));
        assert!(contents.contains(&"# Nested\n\nContent"));
    }

    #[test]
    fn test_load_markdown_files_empty_dir() {
        let dir = tempfile::tempdir().unwrap();
        let files = load_markdown_files(dir.path());
        assert!(files.is_empty());
    }
}
