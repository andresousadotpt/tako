use std::collections::VecDeque;

use tantivy::tokenizer::{
    LowerCaser, SimpleTokenizer, TextAnalyzer, Token, TokenFilter, TokenStream, Tokenizer,
};

pub const CODE_TOKENIZER: &str = "code";

pub fn code_analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(SplitCamelCase)
        .filter(LowerCaser)
        .build()
}

#[derive(Clone)]
pub struct SplitCamelCase;

impl TokenFilter for SplitCamelCase {
    type Tokenizer<T: Tokenizer> = SplitCamelCaseFilter<T>;

    fn transform<T: Tokenizer>(self, tokenizer: T) -> SplitCamelCaseFilter<T> {
        SplitCamelCaseFilter { inner: tokenizer }
    }
}

#[derive(Clone)]
pub struct SplitCamelCaseFilter<T> {
    inner: T,
}

impl<T: Tokenizer> Tokenizer for SplitCamelCaseFilter<T> {
    type TokenStream<'a> = SplitCamelCaseStream<T::TokenStream<'a>>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Self::TokenStream<'a> {
        SplitCamelCaseStream {
            inner: self.inner.token_stream(text),
            pending: VecDeque::new(),
            current: Token::default(),
            next_position: 0,
        }
    }
}

pub struct SplitCamelCaseStream<S> {
    inner: S,
    pending: VecDeque<Token>,
    current: Token,
    next_position: usize,
}

impl<S: TokenStream> SplitCamelCaseStream<S> {
    fn queue_next_word(&mut self) -> bool {
        if !self.inner.advance() {
            return false;
        }
        let word = self.inner.token().clone();
        let parts = camel_case_parts(&word.text);
        self.queue(&word, 0..word.text.len());
        if parts.len() > 1 {
            for part in parts {
                self.queue(&word, part);
            }
        }
        true
    }

    fn queue(&mut self, word: &Token, range: std::ops::Range<usize>) {
        self.pending.push_back(Token {
            offset_from: word.offset_from + range.start,
            offset_to: word.offset_from + range.end,
            position: self.next_position,
            text: word.text[range].to_string(),
            position_length: 1,
        });
        self.next_position += 1;
    }
}

impl<S: TokenStream> TokenStream for SplitCamelCaseStream<S> {
    fn advance(&mut self) -> bool {
        if self.pending.is_empty() && !self.queue_next_word() {
            return false;
        }
        match self.pending.pop_front() {
            Some(token) => {
                self.current = token;
                true
            }
            None => false,
        }
    }

    fn token(&self) -> &Token {
        &self.current
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.current
    }
}

pub fn camel_case_parts(word: &str) -> Vec<std::ops::Range<usize>> {
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    for index in 1..chars.len() {
        if starts_new_part(&chars, index) {
            let at = chars[index].0;
            parts.push(start..at);
            start = at;
        }
    }
    parts.push(start..word.len());
    parts
}

fn starts_new_part(chars: &[(usize, char)], index: usize) -> bool {
    let before = chars[index - 1].1;
    let here = chars[index].1;
    let after = chars.get(index + 1).map(|(_, next)| *next);
    let lower_to_upper = !before.is_uppercase() && here.is_uppercase();
    let acronym_end =
        before.is_uppercase() && here.is_uppercase() && after.is_some_and(char::is_lowercase);
    lower_to_upper || acronym_end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(text: &str) -> Vec<String> {
        let mut analyzer = code_analyzer();
        let mut stream = analyzer.token_stream(text);
        let mut found = Vec::new();
        while stream.advance() {
            found.push(stream.token().text.clone());
        }
        found
    }

    #[test]
    fn splits_camel_case_and_keeps_the_whole_word() {
        assert_eq!(
            tokens("getUserName"),
            ["getusername", "get", "user", "name"]
        );
    }

    #[test]
    fn splits_snake_case() {
        assert_eq!(tokens("get_user_name"), ["get", "user", "name"]);
    }

    #[test]
    fn keeps_an_acronym_together() {
        assert_eq!(tokens("HTTPServer"), ["httpserver", "http", "server"]);
    }

    #[test]
    fn splits_a_path() {
        assert_eq!(tokens("src/net/retry.rs"), ["src", "net", "retry", "rs"]);
    }

    #[test]
    fn a_plain_word_stays_one_token() {
        assert_eq!(tokens("retry"), ["retry"]);
        assert_eq!(tokens("RETRY"), ["retry"]);
    }
}
