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

use gql_rs::ast::{
    DeleteMode, GraphExpressionValue, MatchClause, PatternElement, PrimitiveResultStatement, ProgramActivity, ProgramBody,
    Query, QueryClause, QueryClauses, Statement, TransactionActivity, TransactionIntent,
};
use gql_rs::{QueryAST, analyze, parse};

fn clauses(statement: &Statement) -> &QueryClauses {
    let Statement::Query(Query::Basic(query)) = statement else {
        panic!("expected a data-access pipeline, got {statement:?}");
    };
    query
}

#[test]
fn match_insert_reuses_matched_node_bindings() {
    let ast = analyze(
        "MATCH (a:Person), (b:Person)\n\
                       WHERE a.name = 'P1' AND b.name = 'P3'\n\
                       INSERT (a)-[:LIKES]->(b)",
    )
    .unwrap();
    let query = clauses(ast.single_statement().unwrap());
    let [
        QueryClause::Match(MatchClause::Required { pattern, .. }),
        QueryClause::Insert(insert),
    ] = query.pipeline.as_slice()
    else {
        panic!("expected MATCH and INSERT");
    };
    assert!(pattern.where_clause.is_some());
    let elements = &insert.patterns[0].elements;
    assert_eq!(elements.len(), 3);
    assert!(matches!(&elements[0], PatternElement::Node(node) if node.id.as_deref() == Some("a")));
    assert!(matches!(&elements[2], PatternElement::Node(node) if node.id.as_deref() == Some("b")));
    assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
    assert!(query.result_statement.is_none());
}

#[test]
fn mutation_pipeline_preserves_order_and_clause_spans() {
    let ast = analyze("MATCH (n)\nSET n.active = TRUE\nREMOVE n.oldProperty\nDELETE n").unwrap();
    let query = clauses(ast.single_statement().unwrap());
    let [
        QueryClause::Match(MatchClause::Required { span, .. }),
        QueryClause::Set(set),
        QueryClause::Remove(remove),
        QueryClause::Delete(delete),
    ] = query.pipeline.as_slice()
    else {
        panic!("expected MATCH, SET, REMOVE, DELETE in source order")
    };
    assert_eq!(
        [
            span.start_line,
            set.span.start_line,
            remove.span.start_line,
            delete.span.start_line
        ],
        [1, 2, 3, 4]
    );
    assert_eq!(span.start_col, 0);
    assert_eq!((query.span.start_line, query.span.end_line), (1, 4));
    assert!(query.result_statement.is_none());
    assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
}

#[test]
fn reads_and_repeated_mutations_can_follow_insert() {
    let ast = analyze("MATCH (n) INSERT (m) SET m.name = 'Nicola' INSERT (p) MATCH (q) RETURN p, q").unwrap();
    let query = clauses(ast.single_statement().unwrap());
    assert!(matches!(
        query.pipeline.as_slice(),
        [
            QueryClause::Match(_),
            QueryClause::Insert(_),
            QueryClause::Set(_),
            QueryClause::Insert(_),
            QueryClause::Match(_),
        ]
    ));
    assert!(matches!(
        query.result_statement,
        Some(PrimitiveResultStatement::Return { .. })
    ));
    assert!(analyze("MATCH (n) INSERT (m) RETURN missing").is_err());
    assert!(analyze("MATCH (n) SET m.name = 'Nicola' INSERT (m)").is_err());
    assert!(analyze("REMOVE m.name INSERT (m)").is_err());
    assert!(analyze("MATCH (n) DELETE missing").is_err());
}

#[test]
fn focused_insert_keeps_graph_context_and_write_intent() {
    for source in ["USE social INSERT (m)", "USE social MATCH (n) INSERT (m) RETURN m"] {
        let ast = analyze(source).unwrap();
        let Statement::Focused(focused) = ast.single_statement().unwrap() else {
            panic!("expected graph focus for {source}");
        };
        assert!(matches!(&focused.graph_expression.value, GraphExpressionValue::NameOrVariable(name) if name == "social"));
        assert!(
            clauses(&focused.statement)
                .pipeline
                .iter()
                .any(|clause| matches!(clause, QueryClause::Insert(_)))
        );
        assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
    }
}

#[test]
fn pagination_and_explicit_next_stay_at_their_respective_levels() {
    let ast = analyze("MATCH (n) ORDER BY n.name LIMIT 1 INSERT (m) RETURN m NEXT YIELD m RETURN m").unwrap();
    let ProgramBody::Activity {
        activity: ProgramActivity::Transaction(TransactionActivity::WithBody { body, .. }),
        ..
    } = &ast.body
    else {
        panic!("expected transaction body")
    };
    assert!(matches!(
        clauses(&body.statements.first).pipeline.as_slice(),
        [QueryClause::Match(_), QueryClause::Page(_), QueryClause::Insert(_),]
    ));
    assert_eq!(body.statements.continuations.len(), 1);
    assert!(body.statements.continuations[0].yield_clause.is_some());
    assert!(analyze("INSERT (m) NEXT YIELD m RETURN m").is_err());
}

#[test]
fn delete_modes_are_preserved_for_standalone_and_pipeline_statements() {
    for (modifier, expected_mode) in [
        ("", DeleteMode::Unspecified),
        ("DETACH ", DeleteMode::Detach),
        ("NODETACH ", DeleteMode::NoDetach),
    ] {
        for source in [format!("{modifier}DELETE n"), format!("MATCH (n) {modifier}DELETE n")] {
            let ast = parse(&source).unwrap();
            let query = clauses(ast.single_statement().unwrap());
            let Some(QueryClause::Delete(delete)) = query.pipeline.last() else {
                panic!("expected DELETE")
            };
            assert_eq!(delete.delete_clause.mode, expected_mode);
            assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
        }
    }
}

#[test]
fn omitted_result_and_explicit_finish_survive_json_round_trip() {
    for (source, explicit_finish) in [("INSERT (m)", false), ("INSERT (m) FINISH", true)] {
        let ast = analyze(source).unwrap();
        let json = serde_json::to_value(&ast).unwrap();
        let query = &json["body"]["Activity"]["activity"]["Transaction"]["WithBody"]["body"]["statements"]["first"]["Query"]
            ["Basic"];
        assert!(query["pipeline"][0]["Insert"].is_object());
        if explicit_finish {
            assert!(query["result_statement"]["Finish"].is_object());
        } else {
            assert!(query["result_statement"].is_null());
        }

        let decoded: QueryAST = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), json);
    }
}

#[test]
fn mutations_are_rejected_in_read_only_query_contexts() {
    for source in [
        "RETURN 1 UNION { INSERT (n) RETURN n }",
        "RETURN 1 UNION CALL { INSERT (n) } RETURN 2",
        "RETURN VALUE { INSERT (n) RETURN n }",
        "RETURN EXISTS { INSERT (n) FINISH }",
        "SELECT n FROM { INSERT (n) RETURN n }",
    ] {
        assert!(analyze(source).is_err(), "unexpectedly accepted {source}");
    }
    assert!(analyze("RETURN 1 UNION RETURN 2").is_ok());
    assert!(analyze("RETURN VALUE { RETURN 1 }").is_ok());
}
