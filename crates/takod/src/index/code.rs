use std::fs;
use std::path::Path;

use tantivy::collector::TopDocs;
use tantivy::directory::INDEX_WRITER_LOCK;
use tantivy::query::{BooleanQuery, Occur, Query, QueryParser, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value,
};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

use crate::index::chunks::{Chunk, chunk_id_text};
use crate::index::tokenizer::{CODE_TOKENIZER, code_analyzer};

const WRITER_THREADS: usize = 1;
const WRITER_MEMORY_BYTES: usize = 20_000_000;
const SYMBOL_BOOST: f32 = 3.0;
const PATH_BOOST: f32 = 2.0;

#[derive(Debug, Clone, Copy)]
pub struct CodeFields {
    pub chunk_id: Field,
    pub repo: Field,
    pub path: Field,
    pub symbol: Field,
    pub lang: Field,
    pub body: Field,
}

pub struct ChunkPlace<'a> {
    pub repo: Option<&'a str>,
    pub path: &'a str,
    pub lang: Option<&'a str>,
}

pub struct CodeFilter<'a> {
    pub repo: Option<&'a str>,
    pub lang: Option<&'a str>,
}

fn schema() -> (Schema, CodeFields) {
    let mut builder = Schema::builder();
    let code_text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(CODE_TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let fields = CodeFields {
        chunk_id: builder.add_text_field("chunk_id", STRING | STORED),
        repo: builder.add_text_field("repo", STRING),
        path: builder.add_text_field("path", code_text.clone()),
        symbol: builder.add_text_field("symbol", code_text.clone()),
        lang: builder.add_text_field("lang", STRING),
        body: builder.add_text_field("body", code_text),
    };
    (builder.build(), fields)
}

#[derive(Clone)]
pub struct CodeIndex {
    index: Index,
    fields: CodeFields,
}

impl CodeIndex {
    pub fn open_or_create(folder: &Path) -> tantivy::Result<CodeIndex> {
        let (schema, fields) = schema();
        let _ = fs::remove_file(folder.join(&INDEX_WRITER_LOCK.filepath));
        let directory = tantivy::directory::MmapDirectory::open(folder)?;
        let index = Index::open_or_create(directory, schema)?;
        index.tokenizers().register(CODE_TOKENIZER, code_analyzer());
        Ok(CodeIndex { index, fields })
    }

    pub fn writer(&self) -> tantivy::Result<CodeWriter> {
        let writer = self
            .index
            .writer_with_num_threads(WRITER_THREADS, WRITER_MEMORY_BYTES)?;
        Ok(CodeWriter {
            writer,
            fields: self.fields,
        })
    }

    pub fn reader(&self) -> tantivy::Result<CodeReader> {
        let reader = self
            .index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(CodeReader {
            reader,
            index: self.clone(),
        })
    }
}

pub struct CodeWriter {
    writer: IndexWriter,
    fields: CodeFields,
}

impl CodeWriter {
    pub fn add(&self, place: &ChunkPlace, chunk: &Chunk) -> tantivy::Result<()> {
        let chunk_id = chunk_id_text(&chunk.id);
        self.writer
            .delete_term(Term::from_field_text(self.fields.chunk_id, &chunk_id));
        let mut document = TantivyDocument::default();
        document.add_text(self.fields.chunk_id, &chunk_id);
        if let Some(repo) = place.repo {
            document.add_text(self.fields.repo, repo);
        }
        document.add_text(self.fields.path, place.path);
        if let Some(lang) = place.lang {
            document.add_text(self.fields.lang, lang);
        }
        document.add_text(self.fields.body, &chunk.text);
        self.writer.add_document(document).map(|_| ())
    }

    pub fn delete(&self, chunk_id: &str) {
        self.writer
            .delete_term(Term::from_field_text(self.fields.chunk_id, chunk_id));
    }

    pub fn commit(&mut self) -> tantivy::Result<()> {
        self.writer.commit().map(|_| ())
    }

    pub fn close(self) -> tantivy::Result<()> {
        self.writer.wait_merging_threads()
    }
}

pub struct CodeReader {
    reader: IndexReader,
    index: CodeIndex,
}

impl CodeReader {
    pub fn reload(&self) -> tantivy::Result<()> {
        self.reader.reload()
    }

    pub fn search(
        &self,
        text: &str,
        filter: &CodeFilter,
        limit: usize,
    ) -> tantivy::Result<Vec<String>> {
        let fields = self.index.fields;
        let searcher = self.reader.searcher();
        let query = self.query(text, filter);
        let top = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut chunk_ids = Vec::with_capacity(top.len());
        for (_, address) in top {
            let document: TantivyDocument = searcher.doc(address)?;
            if let Some(chunk_id) = document
                .get_first(fields.chunk_id)
                .and_then(|value| value.as_str())
            {
                chunk_ids.push(chunk_id.to_string());
            }
        }
        Ok(chunk_ids)
    }

    fn query(&self, text: &str, filter: &CodeFilter) -> BooleanQuery {
        let fields = self.index.fields;
        let mut parser = QueryParser::for_index(
            &self.index.index,
            vec![fields.symbol, fields.path, fields.body],
        );
        parser.set_field_boost(fields.symbol, SYMBOL_BOOST);
        parser.set_field_boost(fields.path, PATH_BOOST);
        let (words, _) = parser.parse_query_lenient(text);
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![(Occur::Must, words)];
        for (field, value) in [(fields.repo, filter.repo), (fields.lang, filter.lang)] {
            if let Some(value) = value {
                clauses.push((Occur::Must, exact(field, value)));
            }
        }
        BooleanQuery::new(clauses)
    }
}

fn exact(field: Field, value: &str) -> Box<dyn Query> {
    Box::new(TermQuery::new(
        Term::from_field_text(field, value),
        IndexRecordOption::Basic,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::chunks;

    fn index_with(files: &[(&str, &str)]) -> (tempfile::TempDir, CodeReader) {
        let folder = tempfile::tempdir().unwrap();
        let index = CodeIndex::open_or_create(folder.path()).unwrap();
        let mut writer = index.writer().unwrap();
        for (path, text) in files {
            let place = ChunkPlace {
                repo: Some("github.com/acme/api"),
                path,
                lang: chunks::language(Path::new(path)),
            };
            for chunk in chunks::cut("github.com/acme/api", path, text) {
                writer.add(&place, &chunk).unwrap();
            }
        }
        writer.commit().unwrap();
        writer.close().unwrap();
        let reader = index.reader().unwrap();
        (folder, reader)
    }

    fn no_filter() -> CodeFilter<'static> {
        CodeFilter {
            repo: None,
            lang: None,
        }
    }

    #[test]
    fn finds_camel_case_by_its_words() {
        let (_folder, reader) = index_with(&[("src/user.rs", "fn getUserName() {}\n")]);
        assert_eq!(
            reader.search("user name", &no_filter(), 10).unwrap().len(),
            1
        );
        assert_eq!(
            reader
                .search("getUserName", &no_filter(), 10)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn finds_a_file_by_its_path() {
        let (_folder, reader) = index_with(&[("src/net/retry.rs", "fn backoff() {}\n")]);
        assert_eq!(reader.search("retry", &no_filter(), 10).unwrap().len(), 1);
    }

    #[test]
    fn filters_by_language() {
        let (_folder, reader) = index_with(&[
            ("src/retry.rs", "fn retry() {}\n"),
            ("web/retry.ts", "function retry() {}\n"),
        ]);
        let typescript = CodeFilter {
            repo: None,
            lang: Some("typescript"),
        };
        assert_eq!(reader.search("retry", &typescript, 10).unwrap().len(), 1);
        assert_eq!(reader.search("retry", &no_filter(), 10).unwrap().len(), 2);
    }

    #[test]
    fn a_query_with_bad_syntax_still_searches() {
        let (_folder, reader) = index_with(&[("src/retry.rs", "fn retry() {}\n")]);
        assert!(reader.search("retry(\"", &no_filter(), 10).is_ok());
    }
}
