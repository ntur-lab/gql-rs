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

use gql_rs::{analyze, ast::*};

#[test]
fn preserves_mixed_definitions_and_three_explicit_continuations() {
    let ast = analyze(include_str!("../fixtures/ast/transactions/procedure_preamble_next.gql")).unwrap();
    let ProgramBody::Activity {
        activity:
            ProgramActivity::Transaction(TransactionActivity::WithBody {
                start: Some(start),
                body,
                end: Some(EndTransactionCommand::Commit { span: commit }),
                ..
            }),
        session_close: Some(close),
    } = &ast.body
    else {
        panic!("expected full program");
    };
    let Some(AtSchemaClause {
        schema: SchemaReference::Absolute { path },
        ..
    }) = &body.at_schema
    else {
        panic!("expected an absolute schema");
    };
    assert_eq!(path, &["myschemas", "social"]);
    let [
        BindingVariableDefinition::Value(value),
        BindingVariableDefinition::Graph(graph),
        BindingVariableDefinition::BindingTable(table),
    ] = body.definitions.as_slice()
    else {
        panic!("expected ordered mixed definitions");
    };
    assert_eq!((&*value.name, &*graph.name, &*table.name), ("x", "g", "t"));
    assert!(value.declared_type.as_ref().unwrap().explicitly_typed);
    assert!(graph.property_keyword);
    assert!(table.binding_keyword);
    assert!(matches!(
        graph.initializer.value,
        GraphExpressionValue::Current { property: true }
    ));
    let BindingTableExpressionValue::Query(query) = &table.initializer.value else {
        panic!("expected nested table query");
    };
    let Query::Nested(nested) = query.as_ref() else {
        panic!("expected full nested body");
    };
    assert_eq!(nested.body.definitions.len(), 1);

    assert_eq!(body.statements.iter().count(), 4);
    for (continuation, expected) in body.statements.continuations.iter().zip(["x", "b", "c"]) {
        assert!(matches!(continuation.statement, Statement::Query(_)));
        assert_eq!(
            continuation.yield_clause.as_ref().unwrap().items[0].column_name,
            expected
        );
    }
    assert_eq!(start.span.start_line, 1);
    assert_eq!(commit.start_line, 10);
    assert_eq!(close.span.end_line, 11);

    let json = serde_json::to_value(&ast).unwrap();
    let decoded: QueryAST = serde_json::from_value(json.clone()).unwrap();
    decoded.validate().unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), json);
}

#[test]
fn validates_initializers_without_leaking_nested_locals() {
    assert!(analyze("VALUE x = missing RETURN x").is_err());
    assert!(analyze("VALUE x :: BOOL = 1 RETURN x").is_err());
    assert!(analyze("VALUE x :: INT = 1 VALUE y :: BOOL = x RETURN y").is_err());
    assert!(analyze("MATCH (n) NEXT RETURN n").is_ok());
    assert!(analyze("VALUE x = y VALUE y = 1 RETURN x").is_err());
    assert!(analyze("VALUE x = 1 VALUE x = 2 RETURN x").is_err());
    assert!(analyze("BINDING TABLE t = { VALUE hidden = 1 RETURN hidden AS visible } RETURN hidden").is_err());
    assert!(analyze("CALL { VALUE hidden = 1 RETURN hidden AS visible } RETURN hidden").is_err());
    assert!(analyze(include_str!("../fixtures/ast/procedures/inline_preamble.gql")).is_ok());
}

#[test]
fn calculates_write_intent_through_nested_inline_body_and_next() {
    let ast = analyze("START TRANSACTION RETURN 1 NEXT CALL { INSERT (n:Person) FINISH } FINISH COMMIT").unwrap();
    assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
}

#[test]
fn preserves_catalog_and_delimited_initializer_references() {
    let ast = analyze("GRAPH g = my_schema.my_graph TABLE t = `my table` RETURN 1").unwrap();
    let ProgramBody::Activity {
        activity: ProgramActivity::Transaction(TransactionActivity::WithBody { body, .. }),
        ..
    } = &ast.body
    else {
        panic!("expected procedure body");
    };
    let [
        BindingVariableDefinition::Graph(graph),
        BindingVariableDefinition::BindingTable(table),
    ] = body.definitions.as_slice()
    else {
        panic!("expected graph and table definitions");
    };
    let GraphExpressionValue::Catalog(reference) = &graph.initializer.value else {
        panic!("expected structured catalog graph reference");
    };
    assert_eq!(reference.parent, ["my_schema"]);
    assert_eq!(reference.name, "my_graph");
    assert!(matches!(&table.initializer.value, BindingTableExpressionValue::DelimitedName(name) if name == "my table"));
    assert!(analyze("GRAPH g = VARIABLE missing RETURN 1").is_err());
}

#[test]
fn rejects_next_yield_of_unprojected_column() {
    analyze("RETURN 1 AS a NEXT YIELD a AS x RETURN x").expect("NEXT YIELD should accept a projected column");

    let source = "RETURN 1 AS a NEXT YIELD missing AS x RETURN x";
    gql_rs::parse(source).expect("the query should be syntactically valid");

    assert!(
        analyze(source).is_err(),
        "NEXT YIELD should reject a column absent from the previous result"
    );
}

#[test]
fn semantic_types_survive_pipeline_and_next_boundaries() {
    for source in [
        "LET x = 'text' LET y = x RETURN y + 1",
        "VALUE x = 'text' RETURN x + 1",
        "FOR x IN ['text'] RETURN x + 1",
        "RETURN 'text' AS x NEXT YIELD x AS y RETURN y + 1",
    ] {
        let error = analyze(source).expect_err(source);
        assert!(
            error.to_string().contains("requires compatible numeric"),
            "{source}: {error}"
        );
    }

    analyze("LET x = 1 LET y = x RETURN y AS column NEXT YIELD column AS z RETURN z + 1").unwrap();
}

#[test]
fn semantic_types_check_nested_scopes_and_mixed_pipelines() {
    for source in [
        "LET x = 'text' CALL (x) { RETURN x AS result } RETURN result + 1",
        "CALL { RETURN 'text' AS result } RETURN result + 1",
        "SELECT x + 1 FROM { RETURN 'text' AS x }",
        "LET x = 'text' MATCH (n) SET n.age = x + 1",
        "LET target = 1 MATCH (n) SET target.flag = TRUE",
        "FOR x IN [1] WITH ORDINALITY i RETURN UPPER(i)",
        "LET x = 1 RETURN CASE x WHEN 'one' THEN 1 ELSE 0 END",
        "LET x = 1 FILTER x RETURN x",
        "LET x = 1 RETURN x AS a UNION LET x = 'text' RETURN x AS a",
    ] {
        gql_rs::parse(source).expect(source);
        assert!(
            matches!(analyze(source), Err(gql_rs::GqlError::Validation { .. })),
            "{source}"
        );
    }

    analyze("LET x = 1 CALL { VALUE x = 'text' RETURN x AS result } RETURN x + 1, UPPER(result)").unwrap();
    analyze("CALL p() YIELD score RETURN score + 1").unwrap();
    analyze("MATCH (n)-[e]->{1,3}(m) RETURN SIZE(e)").unwrap();
}

#[test]
fn next_checks_projected_names_and_restricts_explicit_yield_scope() {
    analyze("LET x = 1 RETURN * NEXT YIELD x AS y RETURN y + 1").unwrap();
    analyze("RETURN 1 NEXT YIELD inferred_name RETURN inferred_name").unwrap();

    for source in [
        "LET x = 1 RETURN * NEXT YIELD missing RETURN missing",
        "RETURN 1 AS x, 2 AS y NEXT YIELD x RETURN y",
        "MATCH (n) FINISH NEXT YIELD n RETURN n",
        "LET x = 1 CALL (missing) { RETURN 1 AS result } RETURN result",
        "LET x = 1 LET y = 2 CALL (x) { RETURN y AS result } RETURN result",
    ] {
        gql_rs::parse(source).expect(source);
        assert!(
            matches!(analyze(source), Err(gql_rs::GqlError::Validation { .. })),
            "{source}"
        );
    }
}

#[test]
fn explicitly_empty_inline_call_scope_does_not_inherit_bindings() {
    let omitted = "LET x = 1 CALL { RETURN x AS result } RETURN result";
    let empty = "LET x = 1 CALL () { RETURN x AS result } RETURN result";
    analyze(omitted).unwrap();
    gql_rs::parse(empty).expect("an explicitly empty capture list is valid syntax");
    let error = analyze(empty).expect_err("CALL () must not capture x");
    assert!(error.to_string().contains("Unknown variable 'x'"), "{error}");
}

#[test]
fn inline_call_capture_modes_and_spans_are_preserved() {
    let source = include_str!("../fixtures/ast/procedures/inline_capture_modes.gql");
    let ast = analyze(source).unwrap();
    let Some(Statement::Query(Query::Basic(query))) = ast.single_statement() else {
        panic!("expected a query pipeline");
    };
    let [
        QueryClause::Let(_),
        QueryClause::Call(CallClause::Inline(explicit)),
        QueryClause::Call(CallClause::Inline(empty)),
        QueryClause::Call(CallClause::Inline(inherited)),
    ] = query.pipeline.as_slice()
    else {
        panic!("expected three inline calls");
    };
    let explicit = explicit.captures.as_ref().unwrap();
    let [capture] = explicit.bindings.as_slice() else {
        panic!("expected one capture");
    };
    assert_eq!(capture.name, "x");
    assert_eq!(
        (capture.span.start_line, capture.span.start_col, capture.span.end_col),
        (2, 6, 7)
    );
    assert!(empty.captures.as_ref().unwrap().bindings.is_empty());
    assert!(inherited.captures.is_none());

    let duplicate = "LET x = 1 CALL (x, x) { RETURN x } RETURN x";
    let error = analyze(duplicate).expect_err("duplicate captures are invalid");
    assert!(error.to_string().contains("duplicate variable 'x'"), "{error}");
}

#[test]
fn named_call_keeps_argument_and_yield_spans_and_unknown_effects() {
    let source = "OPTIONAL CALL $$proc(1, GRAPH CURRENT_GRAPH) YIELD amount AS score RETURN score";
    let ast = analyze(source).unwrap();
    let Some(Statement::Query(Query::Basic(query))) = ast.single_statement() else {
        panic!("expected a query pipeline");
    };
    let [QueryClause::Call(CallClause::Named(call))] = query.pipeline.as_slice() else {
        panic!("expected a named call");
    };
    let ProcedureReference::Parameter { name, span } = &call.reference else {
        panic!("expected a substituted procedure reference");
    };
    assert!(call.is_optional);
    assert_eq!(name, "$$proc");
    let fragment = |span: &Span| &source[span.start_col as usize..span.end_col as usize];
    assert_eq!(fragment(span), "$$proc");
    assert_eq!(fragment(&call.arguments[0].span), "1");
    assert_eq!(fragment(&call.arguments[1].span), "GRAPH CURRENT_GRAPH");
    let yielded = &call.yield_items.as_ref().unwrap().items[0];
    assert_eq!(fragment(&yielded.column_span), "amount");
    assert_eq!(fragment(yielded.alias_span.as_ref().unwrap()), "score");
    assert_eq!(ast.transaction_intent(), TransactionIntent::Unknown);
    assert!(ast.transaction_intent().requires_write_tx());

    analyze("CALL p() YIELD amount AS score NEXT YIELD score RETURN score").unwrap();
    assert!(analyze("CALL p() YIELD amount AS score NEXT YIELD amount RETURN amount").is_err());
    assert!(analyze("CALL p() YIELD a AS score, b AS score RETURN score").is_err());
    analyze("CALL \"__INLINE_CALL__\"() RETURN 1").unwrap();

    let nested = analyze("RETURN TABLE { CALL p() YIELD score RETURN score }").unwrap();
    assert_eq!(nested.transaction_intent(), TransactionIntent::Unknown);
}
