use anyhow::Result;
use rig::{client::CompletionClient, providers::ollama};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const REJECTION_MESSAGE: &str = "I'm sorry. I don't know how to answer that question.";

const INPUT_PREAMBLE: &str = "\
    You are a topic classifier. Determine whether the user's question is related to \
    amateur radio, physics, or general science. Be generous — tangentially related \
    questions (e.g. electronics, antennas, math used in physics, weather phenomena) \
    should be considered on-topic.";

const OUTPUT_PREAMBLE: &str = "\
    You are a response validator. Given a question and an answer, determine: \
    (1) whether the answer is related to amateur radio, physics, or general science, and \
    (2) whether the answer is relevant to the question that was asked.";

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct InputValidation {
    /// Whether the question relates to amateur radio, physics, or general science
    pub is_on_topic: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct OutputValidation {
    /// Whether the answer relates to amateur radio, physics, or general science
    pub is_on_topic: bool,
    /// Whether the answer actually addresses the original question
    pub is_relevant_to_question: bool,
}

/// Validate that a question is on-topic (amateur radio, physics, or general science).
///
/// Returns `Ok(true)` if on-topic, `Ok(false)` if off-topic.
/// Fails closed: extractor errors are logged and treated as off-topic.
pub async fn validate_input(client: &ollama::Client, model: &str, question: &str) -> Result<bool> {
    let extractor = client
        .extractor::<InputValidation>(model)
        .preamble(INPUT_PREAMBLE)
        .build();

    match extractor.extract(question).await {
        Ok(validation) => Ok(validation.is_on_topic),
        Err(e) => {
            tracing::warn!(error = %e, "Input guardrail extractor failed, rejecting question");
            Ok(false)
        }
    }
}

/// Validate that an answer is on-topic and relevant to the original question.
///
/// Returns `Ok(true)` only if both checks pass.
/// Fails closed: extractor errors are logged and treated as off-topic.
pub async fn validate_output(
    client: &ollama::Client,
    model: &str,
    question: &str,
    answer: &str,
) -> Result<bool> {
    let extractor = client
        .extractor::<OutputValidation>(model)
        .preamble(OUTPUT_PREAMBLE)
        .build();

    let prompt = format!("Question: {question}\n\nAnswer: {answer}");

    match extractor.extract(&prompt).await {
        Ok(validation) => Ok(validation.is_on_topic && validation.is_relevant_to_question),
        Err(e) => {
            tracing::warn!(error = %e, "Output guardrail extractor failed, rejecting answer");
            Ok(false)
        }
    }
}
