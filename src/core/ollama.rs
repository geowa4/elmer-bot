use anyhow::{Context, Result};
use serde_json::Value;
use std::time::Duration;

/// Query the Ollama `/api/show` endpoint and extract the embedding dimensions.
pub(super) async fn detect_embedding_ndims(ollama_url: &str, model: &str) -> Result<usize> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
