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

#[cfg(test)]
mod tests {
    use super::*;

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
}
