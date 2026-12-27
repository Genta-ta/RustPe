//! Editor engine. M0: fondasi buffer & offset; M1 akan memakai `tree-sitter`
//! dengan query dari `assets/tree-sitter-queries/`.

use rustpe_common::Result;

#[derive(Debug, Clone)]
pub struct Document {
    pub text: String,
}

impl Document {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn line_count(&self) -> usize {
        self.text.lines().count()
    }

    pub fn line_at(&self, index: usize) -> Option<&str> {
        self.text.lines().nth(index)
    }

    pub fn replace_range(&mut self, start: usize, end: usize, replacement: &str) -> Result<()> {
        if start > end || end > self.text.len() || !self.text.is_char_boundary(start) || !self.text.is_char_boundary(end) {
            return Err(rustpe_common::CoreError::InvalidPath(
                "rentang byte tidak valid".into(),
            ));
        }
        self.text.replace_range(start..end, replacement);
        Ok(())
    }
}

pub struct EditorEngine {
    pub doc: Document,
}

impl EditorEngine {
    pub fn open(text: impl Into<String>) -> Self {
        Self {
            doc: Document::new(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_range() {
        let mut engine = EditorEngine::open("fn main() {}\n");
        assert_eq!(engine.doc.line_count(), 1);
        engine.doc.replace_range(3, 7, "test").unwrap();
        assert_eq!(engine.doc.text, "fn test() {}\n");
    }
}
