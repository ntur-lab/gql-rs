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
use antlr_rust::token::{TOKEN_DEFAULT_CHANNEL, TOKEN_EOF, Token};
use antlr_rust::TokenSource;

/// Keywords that GQL allows as identifiers (`nonReservedWords` in GQL.g4).
const NON_RESERVED_WORDS: &[&str] = &[
    "ACYCLIC", "BINDING", "BINDINGS", "CONNECTING", "DESTINATION", "DIFFERENT", "DIRECTED", "EDGE", "EDGES",
    "ELEMENT", "ELEMENTS", "FIRST", "GRAPH", "GROUPS", "KEEP", "LABEL", "LABELED", "LABELS", "LAST", "NFC", "NFD",
    "NFKC", "NFKD", "NO", "NODE", "NORMALIZED", "ONLY", "ORDINALITY", "PROPERTY", "READ", "RELATIONSHIP",
    "RELATIONSHIPS", "REPEATABLE", "SHORTEST", "SIMPLE", "SOURCE", "TABLE", "TO", "TRAIL", "TRANSACTION", "TYPE",
    "UNDIRECTED", "VERTEX", "WALK", "WITHOUT", "WRITE", "ZONE",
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

/// `MATCH path = ...`, `(order:Label)`, `[from]`: a reserved word where a variable goes.
fn reserved_word_as_variable(tokens: &[LexedToken]) -> Option<String> {
    tokens.windows(3).find_map(|window| {
        let [before, word, after] = window else { return None };
        let path_variable = matches!(before.kind, gqllexer::MATCH | gqllexer::COMMA) && after.kind == gqllexer::EQUALS_OPERATOR;
        let element_variable = matches!(before.kind, gqllexer::LEFT_PAREN | gqllexer::LEFT_BRACKET)
            && matches!(
                after.kind,
                gqllexer::COLON | gqllexer::RIGHT_PAREN | gqllexer::RIGHT_BRACKET | gqllexer::LEFT_BRACE
            );
        ((path_variable || element_variable) && is_reserved_word(word)).then(|| {
            format!(
                "'{}' is a reserved word and cannot be used as a variable name: choose another name or quote it as `{}`.",
                word.text, word.text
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
                let unquoted = name.text.trim_matches('\'');
                format!(
                    "property names are identifiers, not strings: write {{{unquoted}: ...}} or {{`{unquoted}`: ...}} instead of {{{}: ...}}.",
                    name.text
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
                first.text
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
#[derive(PartialEq)]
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

/// Whether the query has an IN that is neither a FOR's nor a `LET ... IN ... END`'s, in one
/// pass. A LET followed (outside brackets) by IN is a LET expression; followed by a statement
/// keyword it was a LET statement.
fn first_in_predicate(tokens: &[LexedToken]) -> bool {
    let mut open: Vec<Open> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            gqllexer::LEFT_PAREN => open.push(Open::Paren),
            gqllexer::LEFT_BRACKET
            | gqllexer::MINUS_LEFT_BRACKET
            | gqllexer::LEFT_ARROW_BRACKET
            | gqllexer::TILDE_LEFT_BRACKET
            | gqllexer::LEFT_ARROW_TILDE_BRACKET => open.push(Open::Bracket),
            gqllexer::LEFT_BRACE => open.push(Open::Brace),
            gqllexer::CASE => open.push(Open::Case),
            gqllexer::LET => open.push(Open::LetDefinitions),
            gqllexer::RIGHT_PAREN => close(&mut open, |item| *item == Open::Paren),
            gqllexer::RIGHT_BRACKET
            | gqllexer::RIGHT_BRACKET_MINUS
            | gqllexer::BRACKET_RIGHT_ARROW
            | gqllexer::RIGHT_BRACKET_TILDE
            | gqllexer::BRACKET_TILDE_RIGHT_ARROW => close(&mut open, |item| *item == Open::Bracket),
            gqllexer::RIGHT_BRACE => close(&mut open, |item| *item == Open::Brace),
            gqllexer::END => close(&mut open, |item| matches!(item, Open::Case | Open::LetBody)),
            gqllexer::IN => {
                if index >= 2 && tokens[index - 2].kind == gqllexer::FOR {
                    continue;
                }
                match open.last_mut() {
                    Some(top @ Open::LetDefinitions) => *top = Open::LetBody,
                    _ => return true,
                }
            }
            kind if STATEMENT_KEYWORDS.contains(&kind) => {
                while open.last() == Some(&Open::LetDefinitions) {
                    open.pop();
                }
            }
            _ => {}
        }
    }
    false
}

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

/// Closes the innermost construct matching `opener`, together with the LET statements still open
/// inside it. A closer with no matching opener (a broken query) is ignored.
fn close(open: &mut Vec<Open>, opener: impl Fn(&Open) -> bool) {
    if let Some(position) = open.iter().rposition(|item| opener(item)) {
        open.truncate(position);
    }
}
