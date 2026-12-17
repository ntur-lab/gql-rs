// Copyright (c) 2026 NTUR LAB S.r.l. (https://ntur-lab.com)
//
// This file is part of gql-rs (https://ntur-lab.com/gql-rs)
//
// Licensed under the EUPL, Version 1.2 or - as soon they will be approved by
// the European Commission - subsequent versions of the EUPL (the "Licence");
// You may not use this work except in compliance with the Licence.
// You may obtain a copy of the Licence at:
//
// https://joinup.ec.europa.eu/software/page/eupl
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the Licence is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the Licence for the specific language governing permissions and
// limitations under the Licence.
//
// Authors:
//   Ntur Lab S.r.l. <dev@ntur-lab.com>,
//   Nicola Miotto <nicola.miotto@ntur-lab.com>,
//   Matteo Boscolo <matteo.boscolo@ntur-lab.com>

//! Hints appended to syntax errors for mistakes whose ANTLR message points elsewhere.
//!
//! ANTLR reports where parsing stopped, which for some common mistakes is far from the
//! actual cause (`insert (p:Person {'name': 'x'})` fails with "no viable alternative at
//! input 'p'"). When a query fails to parse, its tokens are scanned for those mistakes
//! and the first match is appended to the error message.

use crate::antlr::gqllexer::{self, GQLLexer};
use antlr_rust::InputStream;
use antlr_rust::TokenSource;
use antlr_rust::token::{TOKEN_DEFAULT_CHANNEL, TOKEN_EOF, Token};

/// Keywords that GQL allows as identifiers (`nonReservedWords` in GQL.g4).
const NON_RESERVED_WORDS: &[&str] = &[
    "ACYCLIC",
    "BINDING",
    "BINDINGS",
    "CONNECTING",
    "DESTINATION",
    "DIFFERENT",
    "DIRECTED",
    "EDGE",
    "EDGES",
    "ELEMENT",
    "ELEMENTS",
    "FIRST",
    "GRAPH",
    "GROUPS",
    "KEEP",
    "LABEL",
    "LABELED",
    "LABELS",
    "LAST",
    "NFC",
    "NFD",
    "NFKC",
    "NFKD",
    "NO",
    "NODE",
    "NORMALIZED",
    "ONLY",
    "ORDINALITY",
    "PROPERTY",
    "READ",
    "RELATIONSHIP",
    "RELATIONSHIPS",
    "REPEATABLE",
    "SHORTEST",
    "SIMPLE",
    "SOURCE",
    "TABLE",
    "TO",
    "TRAIL",
    "TRANSACTION",
    "TYPE",
    "UNDIRECTED",
    "VERTEX",
    "WALK",
    "WITHOUT",
    "WRITE",
    "ZONE",
];

/// A default-channel token: its type and its text.
struct LexedToken {
    kind: isize,
    text: String,
}

/// Returns a hint for a query that failed to parse, when it contains a known mistake.
pub(crate) fn syntax_hint(query: &str) -> Option<String> {
    let tokens = lex(query);
    reserved_word_as_variable(&tokens)
        .or_else(|| single_quoted_property_name(&tokens))
        .or_else(|| optional_block_without_match(&tokens))
        .or_else(|| in_predicate(&tokens))
}

/// Default-channel tokens of the query; lexical errors are ignored here (the parser
/// already reports them).
fn lex(query: &str) -> Vec<LexedToken> {
    let mut lexer = GQLLexer::new(InputStream::new(query));
    lexer.remove_error_listeners();
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next_token();
        if token.get_token_type() == TOKEN_EOF {
            break;
        }
        if token.get_channel() == TOKEN_DEFAULT_CHANNEL {
            tokens.push(LexedToken {
                kind: token.get_token_type(),
                text: token.get_text().to_string(),
            });
        }
    }
    tokens
}

/// Longest piece of the query quoted in a hint, in characters.
const MAX_QUOTED_CHARS: usize = 40;

/// The text of a token as quoted in a hint, cut to `MAX_QUOTED_CHARS` so a huge literal does
/// not end up (twice) in the error message.
fn shortened(text: &str) -> String {
    match text.char_indices().nth(MAX_QUOTED_CHARS) {
        Some((cut, _)) => format!("{}...", &text[..cut]),
        None => text.to_string(),
    }
}

/// True for a keyword that cannot be used as an identifier.
fn is_reserved_word(token: &LexedToken) -> bool {
    let is_word = token.text.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && token.text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !is_word || token.kind == gqllexer::REGULAR_IDENTIFIER {
        return false;
    }
    let name = usize::try_from(token.kind)
        .ok()
        .and_then(|kind| gqllexer::_SYMBOLIC_NAMES.get(kind).copied().flatten());
    match name {
        Some(name) => name.eq_ignore_ascii_case(&token.text) && !NON_RESERVED_WORDS.contains(&name),
        None => false,
    }
}

/// `MATCH path = ...`, `(order:Label)`, `-[from]->`: a reserved word where a variable goes.
fn reserved_word_as_variable(tokens: &[LexedToken]) -> Option<String> {
    tokens.windows(3).find_map(|window| {
        let [before, word, after] = window else { return None };
        let path_variable = matches!(before.kind, gqllexer::MATCH | gqllexer::COMMA) && after.kind == gqllexer::EQUALS_OPERATOR;
        let element_variable = (before.kind == gqllexer::LEFT_PAREN || BRACKET_OPENERS.contains(&before.kind))
            && (matches!(after.kind, gqllexer::COLON | gqllexer::RIGHT_PAREN | gqllexer::LEFT_BRACE)
                || BRACKET_CLOSERS.contains(&after.kind));
        ((path_variable || element_variable) && is_reserved_word(word)).then(|| {
            let word = shortened(&word.text);
            format!(
                "'{word}' is a reserved word and cannot be used as a variable name: choose another name or quote it as `{word}`."
            )
        })
    })
}

/// `{'name': 'Lorenzo'}`: a property name written as a single-quoted string.
fn single_quoted_property_name(tokens: &[LexedToken]) -> Option<String> {
    tokens.windows(3).find_map(|window| {
        let [before, name, after] = window else { return None };
        (matches!(before.kind, gqllexer::LEFT_BRACE | gqllexer::COMMA)
            && name.kind == gqllexer::SINGLE_QUOTED_CHARACTER_SEQUENCE
            && after.kind == gqllexer::COLON)
            .then(|| {
                let unquoted = shortened(name.text.trim_matches('\''));
                format!(
                    "property names are identifiers, not strings: write {{{unquoted}: ...}} or {{`{unquoted}`: ...}} instead of {{'{unquoted}': ...}}."
                )
            })
    })
}

/// `OPTIONAL { FOR ... }`: an OPTIONAL block that does not start with MATCH.
fn optional_block_without_match(tokens: &[LexedToken]) -> Option<String> {
    tokens.windows(3).find_map(|window| {
        let [optional, brace, first] = window else { return None };
        (optional.kind == gqllexer::OPTIONAL
            && brace.kind == gqllexer::LEFT_BRACE
            && !matches!(first.kind, gqllexer::MATCH | gqllexer::OPTIONAL))
        .then(|| {
            format!(
                "an OPTIONAL {{ ... }} block may only contain MATCH statements, but this one starts with {}.",
                shortened(&first.text)
            )
        })
    })
}

/// `WHERE n.age IN [40]`: GQL has no IN predicate (IN only appears in FOR and LET ... IN).
fn in_predicate(tokens: &[LexedToken]) -> Option<String> {
    first_in_predicate(tokens).then(|| {
        "GQL has no IN predicate: iterate the list with FOR (FOR x IN [...] MATCH ... WHERE n.prop = x) \
         or compare the values one by one."
            .to_string()
    })
}

/// Constructs still open while scanning for an IN predicate.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Paren,
    Bracket,
    Brace,
    Case,
    /// After LET, before we know whether it is a statement or a `LET ... IN ... END` expression.
    LetDefinitions,
    /// Between the IN and the END of a `LET ... IN ... END` expression.
    LetBody,
}

/// What a closing token closes.
#[derive(Clone, Copy)]
enum Closer {
    Paren,
    Bracket,
    Brace,
    /// END closes a CASE or a LET expression.
    End,
}

impl Closer {
    fn closes(self, open: Open) -> bool {
        matches!(
            (self, open),
            (Closer::Paren, Open::Paren)
                | (Closer::Bracket, Open::Bracket)
                | (Closer::Brace, Open::Brace)
                | (Closer::End, Open::Case | Open::LetBody)
        )
    }
}

/// Stack of open constructs that counts what each closer can close, so a closer without a
/// matching opener (a broken query) is skipped without looking at the stack. Every entry is
/// pushed and popped at most once, so a whole scan is linear.
#[derive(Default)]
struct OpenStack {
    items: Vec<Open>,
    /// Open entries per closer: parentheses, brackets, braces, CASE + LET bodies.
    closable: [usize; 4],
}

impl OpenStack {
    fn slot(open: Open) -> Option<usize> {
        match open {
            Open::Paren => Some(0),
            Open::Bracket => Some(1),
            Open::Brace => Some(2),
            Open::Case | Open::LetBody => Some(3),
            Open::LetDefinitions => None,
        }
    }

    fn push(&mut self, open: Open) {
        if let Some(slot) = Self::slot(open) {
            self.closable[slot] += 1;
        }
        self.items.push(open);
    }

    fn pop(&mut self) -> Option<Open> {
        let open = self.items.pop()?;
        if let Some(slot) = Self::slot(open) {
            self.closable[slot] -= 1;
        }
        Some(open)
    }

    fn top(&self) -> Option<Open> {
        self.items.last().copied()
    }

    /// Closes the innermost construct `closer` closes, with the LET statements and unclosed
    /// constructs above it.
    fn close(&mut self, closer: Closer) {
        if self.closable[closer as usize] == 0 {
            return;
        }
        while let Some(open) = self.pop() {
            if closer.closes(open) {
                return;
            }
        }
    }

    /// LET definitions on top turn into the body of a LET expression.
    fn start_let_body(&mut self) {
        self.pop();
        self.push(Open::LetBody);
    }

    /// LETs still waiting on top were LET statements.
    fn end_let_statements(&mut self) {
        while self.top() == Some(Open::LetDefinitions) {
            self.pop();
        }
    }
}

/// Whether the query has an IN that is neither a FOR's nor a `LET ... IN ... END`'s, in one
/// pass. A LET followed (outside brackets) by IN is a LET expression; followed by a statement
/// keyword it was a LET statement. `LET x = n.age IN [...]` as a statement reads like a LET
/// expression at token level, so it gets no hint (no false hint either).
fn first_in_predicate(tokens: &[LexedToken]) -> bool {
    let mut open = OpenStack::default();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            gqllexer::LEFT_PAREN => open.push(Open::Paren),
            kind if BRACKET_OPENERS.contains(&kind) => open.push(Open::Bracket),
            gqllexer::LEFT_BRACE => open.push(Open::Brace),
            gqllexer::CASE => open.push(Open::Case),
            gqllexer::LET => open.push(Open::LetDefinitions),
            gqllexer::RIGHT_PAREN => open.close(Closer::Paren),
            kind if BRACKET_CLOSERS.contains(&kind) => open.close(Closer::Bracket),
            gqllexer::RIGHT_BRACE => open.close(Closer::Brace),
            gqllexer::END => open.close(Closer::End),
            gqllexer::IN => {
                if index >= 2 && tokens[index - 2].kind == gqllexer::FOR {
                    continue;
                }
                if open.top() != Some(Open::LetDefinitions) {
                    return true;
                }
                open.start_let_body();
            }
            kind if STATEMENT_KEYWORDS.contains(&kind) => open.end_let_statements(),
            _ => {}
        }
    }
    false
}

/// Tokens that open a bracket: `[` and the edge forms `-[`, `<-[`, `~[`, `<~[`.
const BRACKET_OPENERS: &[isize] = &[
    gqllexer::LEFT_BRACKET,
    gqllexer::MINUS_LEFT_BRACKET,
    gqllexer::LEFT_ARROW_BRACKET,
    gqllexer::TILDE_LEFT_BRACKET,
    gqllexer::LEFT_ARROW_TILDE_BRACKET,
];

/// Tokens that close a bracket: `]` and the edge forms `]-`, `]->`, `]~`, `]~>`.
const BRACKET_CLOSERS: &[isize] = &[
    gqllexer::RIGHT_BRACKET,
    gqllexer::RIGHT_BRACKET_MINUS,
    gqllexer::BRACKET_RIGHT_ARROW,
    gqllexer::RIGHT_BRACKET_TILDE,
    gqllexer::BRACKET_TILDE_RIGHT_ARROW,
];

/// Keywords that start a statement or clause: after a LET they show it was a LET statement.
const STATEMENT_KEYWORDS: &[isize] = &[
    gqllexer::MATCH,
    gqllexer::OPTIONAL,
    gqllexer::RETURN,
    gqllexer::FILTER,
    gqllexer::WHERE,
    gqllexer::FOR,
    gqllexer::ORDER,
    gqllexer::LIMIT,
    gqllexer::OFFSET,
    gqllexer::FINISH,
    gqllexer::NEXT,
    gqllexer::INSERT,
    gqllexer::SET,
    gqllexer::REMOVE,
    gqllexer::DELETE,
    gqllexer::DETACH,
    gqllexer::NODETACH,
    gqllexer::CALL,
    gqllexer::SELECT,
    gqllexer::YIELD,
    gqllexer::USE,
];

#[cfg(test)]
mod tests {
    use super::syntax_hint;
    use std::time::{Duration, Instant};

    /// Malformed inputs that made the scan rescan its stack: closers without openers, openers
    /// never closed, LETs never resolved. Measured on the hint alone: ANTLR error recovery on
    /// such inputs is slow by itself.
    #[test]
    fn hints_are_found_in_linear_time_on_malformed_input() {
        let n = 20_000;
        for query in [
            format!(
                "MATCH (n) WHERE {} {} n.age IN [40] RETURN n",
                "(".repeat(n),
                "]".repeat(n)
            ),
            format!(
                "MATCH (n) WHERE {} {} n.age IN [40] RETURN n",
                "[".repeat(n),
                ")".repeat(n)
            ),
            format!("RETURN {} {} 1 IN [1]", "CASE ".repeat(n), "} ".repeat(n)),
            format!("RETURN {} {} 1 IN [1]", "(".repeat(n), "END ".repeat(n)),
            format!("{} MATCH (n) WHERE n.age IN [40] RETURN n", "LET x = 1 ".repeat(n)),
            format!(
                "MATCH (n) WHERE {} RETURN LET y = 1 IN y END",
                vec!["n.age IN [40]"; n].join(" OR ")
            ),
        ] {
            let started = Instant::now();
            let hint = syntax_hint(&query).expect("an IN-predicate hint");
            let elapsed = started.elapsed();
            assert!(hint.contains("no IN predicate"), "{hint}");
            assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");
        }
    }

    #[test]
    fn unresolved_let_expressions_hide_no_later_in_predicate() {
        // A LET expression's IN is taken; a later stray IN after its END is still reported.
        assert!(syntax_hint("RETURN LET x = 1 IN x END, 1 IN [1]").is_some());
        assert!(syntax_hint("RETURN LET x = 1 IN x END").is_none());
    }
}
