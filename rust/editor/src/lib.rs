//! Editor engine: buffer teks + syntax highlighting memakai `tree-sitter`
//! dan `highlights.scm` yang dipakai ulang dari AndroidPE.

use std::path::Path;

use serde::Serialize;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language as TsLanguage, Parser, Query, QueryCursor};

use rustpe_common::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    C,
    Cpp,
    Java,
    Json,
    Kotlin,
    Python,
    Xml,
}

impl Language {
    pub fn from_ext(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "c" | "h" => Some(Self::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" => Some(Self::Cpp),
            "java" => Some(Self::Java),
            "json" => Some(Self::Json),
            "kt" | "kts" => Some(Self::Kotlin),
            "py" => Some(Self::Python),
            "xml" => Some(Self::Xml),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_ext)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Java => "java",
            Self::Json => "json",
            Self::Kotlin => "kotlin",
            Self::Python => "python",
            Self::Xml => "xml",
        }
    }

    pub fn ts_language(self) -> TsLanguage {
        match self {
            Self::C => TsLanguage::new(tree_sitter_c::LANGUAGE),
            Self::Cpp => TsLanguage::new(tree_sitter_cpp::LANGUAGE),
            Self::Java => TsLanguage::new(tree_sitter_java::LANGUAGE),
            Self::Json => TsLanguage::new(tree_sitter_json::LANGUAGE),
            Self::Kotlin => TsLanguage::new(tree_sitter_kotlin_ng::LANGUAGE),
            Self::Python => TsLanguage::new(tree_sitter_python::LANGUAGE),
            Self::Xml => TsLanguage::new(tree_sitter_xml::LANGUAGE_XML),
        }
    }

    fn highlights_source(self) -> &'static str {
        match self {
            Self::C => include_str!("../../../app/src/main/assets/tree-sitter-queries/c/highlights.scm"),
            Self::Cpp => include_str!("../../../app/src/main/assets/tree-sitter-queries/cpp/highlights.scm"),
            Self::Java => include_str!("../../../app/src/main/assets/tree-sitter-queries/java/highlights.scm"),
            Self::Json => include_str!("../../../app/src/main/assets/tree-sitter-queries/json/highlights.scm"),
            Self::Kotlin => include_str!("../../../app/src/main/assets/tree-sitter-queries/kotlin/highlights.scm"),
            Self::Python => include_str!("../../../app/src/main/assets/tree-sitter-queries/python/highlights.scm"),
            Self::Xml => include_str!("../../../app/src/main/assets/tree-sitter-queries/xml/highlights.scm"),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: String,
}

/// Petakan capture tree-sitter (gaya Helix/Neovim) ke kategori warna UI.
pub fn category_for_capture(name: &str) -> Option<&'static str> {
    if name.starts_with("keyword") {
        Some("keyword")
    } else if name.starts_with("string") || name.starts_with("escape") || name.starts_with("spell") {
        Some("string")
    } else if name.starts_with("comment") {
        Some("comment")
    } else if name.starts_with("number") || name.starts_with("constant") || name.starts_with("boolean") {
        Some("number")
    } else if name.starts_with("type") {
        Some("type")
    } else if name.starts_with("function") || name.starts_with("constructor") || name.starts_with("method") || name.starts_with("macro") {
        Some("function")
    } else if name.starts_with("variable") || name.starts_with("parameter") || name.starts_with("module") {
        Some("variable")
    } else if name.starts_with("property") || name.starts_with("attribute") || name.starts_with("tag") || name.starts_with("label") || name.starts_with("field") {
        Some("property")
    } else if name.starts_with("operator") || name.starts_with("punctuation") || name.starts_with("delimiter") {
        Some("operator")
    } else {
        None
    }
}

/// Fallback bila query gagal di-parse: kategorikan berdasarkan `node.kind()`.
fn category_for_node(kind: &str) -> Option<&'static str> {
    if kind.contains("comment") || kind == "line_comment" || kind == "block_comment" {
        Some("comment")
    } else if kind.contains("string") || kind.contains("literal") && kind.contains("char") {
        Some("string")
    } else if kind == "integer" || kind == "float" || kind == "decimal_integer_literal" || kind == "boolean" {
        Some("number")
    } else if kind.ends_with("_declaration") || kind.ends_with("_definition") {
        Some("function")
    } else if kind.contains("type") {
        Some("type")
    } else {
        None
    }
}

pub fn highlight(source: &str, lang: Language) -> Result<Vec<HighlightSpan>> {
    let ts_lang = lang.ts_language();
    let mut parser = Parser::new();
    parser
        .set_language(&ts_lang)
        .map_err(|e| CoreError::InvalidPath(format!("set_language: {e}")))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| CoreError::InvalidPath("parse gagal".into()))?;

    let mut spans = Vec::new();
    if let Ok(query) = Query::new(&ts_lang, lang.highlights_source()) {
        let names = query.capture_names();
        let mut cursor = QueryCursor::new();
        let mut caps = cursor.captures(&query, tree.root_node(), source.as_bytes());
        while let Some(&(ref m, idx)) = caps.next() {
            let capture = &m.captures[idx];
            if let Some(kind) = names
                .get(capture.index as usize)
                .and_then(|n| category_for_capture(n))
            {
                let node = capture.node;
                if node.start_byte() < node.end_byte() {
                    spans.push(HighlightSpan {
                        start: node.start_byte(),
                        end: node.end_byte(),
                        kind: kind.to_string(),
                    });
                }
            }
        }
    } else {
        let mut stack = vec![tree.root_node()];
        while let Some(node) = stack.pop() {
            if let Some(kind) = category_for_node(node.kind()) {
                spans.push(HighlightSpan {
                    start: node.start_byte(),
                    end: node.end_byte(),
                    kind: kind.to_string(),
                });
            }
            for i in (0..node.child_count()).rev() {
                if let Some(child) = node.child(i) {
                    stack.push(child);
                }
            }
        }
    }

    // Urutkan: start asc, lalu span terpanjang lebih dulu; buang overlap.
    spans.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<HighlightSpan> = Vec::new();
    for span in spans {
        if out.last().is_none_or(|prev| span.start >= prev.end) {
            out.push(span);
        }
    }
    Ok(out)
}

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
        if start > end
            || end > self.text.len()
            || !self.text.is_char_boundary(start)
            || !self.text.is_char_boundary(end)
        {
            return Err(CoreError::InvalidPath("rentang byte tidak valid".into()));
        }
        self.text.replace_range(start..end, replacement);
        Ok(())
    }
}

/// State dokumen aktif di Rust; `Parser` dibuat per highlight agar `Send`.
pub struct EditorEngine {
    pub doc: Document,
    pub language: Option<Language>,
}

impl EditorEngine {
    pub fn open(path: Option<&Path>, text: impl Into<String>) -> Self {
        Self {
            doc: Document::new(text),
            language: path.and_then(Language::from_path),
        }
    }

    pub fn set_language(&mut self, lang: Option<Language>) {
        self.language = lang;
    }

    pub fn highlight_json(&self) -> Result<String> {
        match self.language {
            Some(lang) => {
                let spans = highlight(&self.doc.text, lang)?;
                Ok(serde_json::to_string(&spans)?)
            }
            None => Ok("[]".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages() {
        assert_eq!(Language::from_ext("kt"), Some(Language::Kotlin));
        assert_eq!(Language::from_ext("JAVA"), Some(Language::Java));
        assert_eq!(Language::from_path(Path::new("/x/Main.java")), Some(Language::Java));
        assert_eq!(Language::from_ext("txt"), None);
    }

    #[test]
    fn highlights_java_keyword_and_string() {
        let src = "class A { String s = \"hi\"; }";
        let spans = highlight(src, Language::Java).unwrap();
        assert!(spans.iter().any(|s| &src[s.start..s.end] == "class" && s.kind == "keyword"));
        assert!(spans.iter().any(|s| &src[s.start..s.end] == "\"hi\"" && s.kind == "string"));
    }

    #[test]
    fn highlights_all_embedded_queries() {
        let samples = [
            (Language::C, "int main() { return 0; }"),
            (Language::Cpp, "int main() { return 0; }"),
            (Language::Java, "public class A {}"),
            (Language::Json, "{\"a\": 1}"),
            (Language::Kotlin, "fun main() {}"),
            (Language::Python, "def main():\n    return 1\n"),
            (Language::Xml, "<a b=\"1\"/>"),
        ];
        for (lang, src) in samples {
            let json = EditorEngine::open(None, src)
                .with_language(lang)
                .highlight_json()
                .unwrap();
            assert!(json.starts_with('['), "{lang:?}: {json}");
        }
    }

    impl EditorEngine {
        fn with_language(mut self, lang: Language) -> Self {
            self.set_language(Some(lang));
            self
        }
    }
}
