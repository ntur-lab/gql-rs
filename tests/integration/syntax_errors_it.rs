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

use gql_rs::{DefaultGQLQueryAnalyzer, GQLQueryAnalyzer, error_handler::error::GqlError};

#[test]
fn analyzer_surfaces_syntax_errors_through_the_error_listener() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();

    let result = analyzer.exec("MATCH (");

    match result {
        Err(GqlError::Parse { message, context }) => {
            assert!(message.contains("Syntax error at line 1, column 7:"));
            assert_eq!(
                context.span,
                Some(gql_rs::Span {
                    start_line: 1,
                    start_col: 7,
                    end_line: 1,
                    end_col: 7,
                })
            );
            assert_eq!(context.code, None);
        }
        other => panic!("Expected parse error from syntax failure, got: {:?}", other),
    }

    assert_eq!(analyzer.get_query(), None);
    assert!(analyzer.get_ast().is_none());
}

mod syntax_error_tests {
    use gql_rs::{DefaultGQLQueryAnalyzer, GQLQueryAnalyzer, GqlError, analyze, parse};

    fn assert_parse_position(error: &GqlError, line: isize, column: isize) {
        assert!(
            matches!(error, GqlError::Parse { .. }),
            "Expected parse error, got: {error:?}"
        );

        let span = error.context().span.as_ref().expect("Expected a source position");

        assert_eq!(span.start_line, line);
        assert_eq!(span.start_col, column);
        assert_eq!(span.end_line, line);
        assert_eq!(span.end_col, column);
    }

    #[test]
    fn syntax_error_at_eof_has_a_source_position() {
        let mut analyzer = DefaultGQLQueryAnalyzer::new();

        let error = analyzer.exec("MATCH (").unwrap_err();

        assert_parse_position(&error, 1, 7);
        assert!(error.message().contains("Syntax error at line 1, column 7:"));
        assert!(analyzer.get_query().is_none());
        assert!(analyzer.get_ast().is_none());
    }

    #[test]
    fn both_stateless_entry_points_reject_lexical_errors() {
        let query = "RETURN \u{0000}42 AS answer";

        let parse_error = parse(query).unwrap_err();
        let analysis_error = analyze(query).unwrap_err();

        assert_parse_position(&parse_error, 1, 7);
        assert_parse_position(&analysis_error, 1, 7);
    }

    #[test]
    fn lexical_error_on_second_line_has_correct_position() {
        let error = analyze("RETURN\n\u{0000}42 AS answer").unwrap_err();

        assert_parse_position(&error, 2, 0);
    }

    #[test]
    fn unicode_columns_count_characters_instead_of_utf8_bytes() {
        let prefix = "RETURN 'è😀' AS answer ";
        analyze(prefix).expect("The prefix must be valid");

        let query = format!("{prefix}\u{0000}");
        let error = analyze(&query).unwrap_err();

        assert_parse_position(&error, 1, prefix.chars().count() as isize);
    }

    #[test]
    fn lexical_failure_clears_state_and_allows_subsequent_success() {
        let mut analyzer = DefaultGQLQueryAnalyzer::new();

        analyzer.exec("RETURN 42 AS answer").unwrap();
        assert!(analyzer.get_ast().is_some());

        let error = analyzer.exec("RETURN \u{0000}42 AS answer").unwrap_err();

        assert_parse_position(&error, 1, 7);
        assert!(analyzer.get_query().is_none());
        assert!(analyzer.get_ast().is_none());

        analyzer.exec("RETURN 42 AS answer").unwrap();

        assert_eq!(analyzer.get_query(), Some("RETURN 42 AS answer"));
        assert!(analyzer.get_ast().is_some());
    }
}

mod syntax_error_hint_tests {
    use gql_rs::{GqlError, parse};

    fn parse_error_message(query: &str) -> String {
        match parse(query) {
            Err(GqlError::Parse { message, .. }) => message,
            other => panic!("Expected a parse error for {query}, got: {other:?}"),
        }
    }

    #[test]
    fn single_quoted_property_name_gets_a_hint() {
        let message = parse_error_message("INSERT (p:Person {'name': 'Lorenzo'}) RETURN p");
        assert!(message.starts_with("Syntax error at line 1"), "{message}");
        assert!(
            message.contains("Hint: property names are identifiers, not strings: write {name: ...} or {`name`: ...}"),
            "{message}"
        );
    }

    #[test]
    fn reserved_word_as_variable_gets_a_hint() {
        let message = parse_error_message("MATCH path=(a)-[r]->(b) RETURN 1");
        assert!(message.contains("Hint: 'path' is a reserved word"), "{message}");
        assert!(message.contains("`path`"), "{message}");
    }

    #[test]
    fn in_predicate_gets_a_hint() {
        let message = parse_error_message("MATCH (n:Actor) WHERE n.age IN [40] RETURN n");
        assert!(message.contains("Hint: GQL has no IN predicate"), "{message}");
    }

    #[test]
    fn ins_of_for_and_let_expressions_get_no_in_hint() {
        // A broken query (unclosed parenthesis) whose INs are all legitimate.
        for query in [
            "FOR x IN [1, 2] RETURN LET y = x IN y END, (x",
            "RETURN LET a = 1 IN CASE WHEN a > 0 THEN LET b = a IN b END ELSE 0 END END, (1",
        ] {
            let message = parse_error_message(query);
            assert!(!message.contains("IN predicate"), "{query}: {message}");
        }
    }

    #[test]
    fn in_predicate_hint_is_found_in_linear_time() {
        // Thousands of IN predicates after a LET statement, with a LET expression at the end.
        let predicates = vec!["n.age IN [40]"; 5_000].join(" OR ");
        let query = format!("LET x = 1 MATCH (n) WHERE {predicates} RETURN LET y = 1 IN y END");
        let started = std::time::Instant::now();
        let message = parse_error_message(&query);
        assert!(message.contains("Hint: GQL has no IN predicate"), "{message}");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn reserved_word_as_edge_variable_gets_a_hint() {
        for query in [
            "MATCH (a)-[from]->(b) RETURN a",
            "MATCH (a)<-[from]-(b) RETURN a",
            "MATCH (a)~[from]~(b) RETURN a",
            "MATCH (a)-[from:KNOWS]->(b) RETURN a",
        ] {
            let message = parse_error_message(query);
            assert!(
                message.contains("Hint: 'from' is a reserved word"),
                "{query}: {message}"
            );
        }
    }

    #[test]
    fn hints_quote_at_most_a_short_piece_of_the_query() {
        let name = "a".repeat(10_000);
        let message = parse_error_message(&format!("INSERT (p:Person {{'{name}': 1}}) RETURN p"));
        let hint = message.split("Hint: ").nth(1).expect("a hint");
        assert!(hint.contains("aaa..."), "{hint}");
        assert!(hint.len() < 400, "hint of {} bytes", hint.len());
    }

    #[test]
    fn in_predicate_gets_a_hint_even_when_the_query_has_a_let() {
        for query in [
            "LET x = 1 MATCH (n:Actor) WHERE n.age IN [40] RETURN n",
            "MATCH (n:Actor) WHERE n.age IN [40] RETURN LET x = 1 IN x END",
            // Earlier LET statement and a later LET expression: the WHERE predicates are still IN predicates.
            "LET x = 1 MATCH (n:Actor) WHERE n.age IN [40] OR n.age IN [41] RETURN LET y = 1 IN y END",
        ] {
            let message = parse_error_message(query);
            assert!(message.contains("Hint: GQL has no IN predicate"), "{query}: {message}");
        }
    }

    #[test]
    fn optional_block_without_match_gets_a_hint() {
        let message = parse_error_message("MATCH (n) OPTIONAL { FOR relId IN [1, 2] MATCH (n)-[r]-(m) } RETURN n");
        assert!(
            message.contains("Hint: an OPTIONAL { ... } block may only contain MATCH statements"),
            "{message}"
        );
    }

    #[test]
    fn unrelated_syntax_errors_get_no_hint() {
        let message = parse_error_message("MATCH (n RETURN n");
        assert!(!message.contains("Hint:"), "{message}");
    }

    #[test]
    fn valid_queries_using_the_same_words_still_parse() {
        for query in [
            "FOR x IN [1, 2] RETURN x",
            "MATCH `path`=(a)-[r]->(b) RETURN `path`",
            "MATCH (n {name: 'Lorenzo'}) RETURN n",
            "MATCH (n) OPTIONAL { MATCH (n)-[r]-(m) } RETURN n",
        ] {
            parse(query).unwrap_or_else(|error| panic!("{query}: {error}"));
        }
    }
}
