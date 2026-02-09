use arrow_array::{types::Float64Type, ArrayRef, FixedSizeListArray, RecordBatch, StringArray};
use lancedb::arrow::arrow_schema::{DataType, Field, Fields, Schema};
use rig::{
    embeddings::{embed::EmbedError, Embedding, TextEmbedder},
    Embed, OneOrMany,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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

/// Arrow schema for the documents table
pub(crate) fn arrow_schema(dims: usize) -> Schema {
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
pub(crate) fn as_record_batch(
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
