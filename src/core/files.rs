use std::path::Path;
use walkdir::WalkDir;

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
