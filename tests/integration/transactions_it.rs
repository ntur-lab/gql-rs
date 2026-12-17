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

fn transaction(ast: &QueryAST) -> (&TransactionActivity, Option<&SessionCloseCommand>) {
    let ProgramBody::Activity {
        activity: ProgramActivity::Transaction(activity),
        session_close,
    } = &ast.body
    else {
        panic!("expected transaction activity");
    };
    (activity, session_close.as_ref())
}

#[test]
fn standalone_transaction_commands_preserve_their_modes_and_spans() {
    for (source, expected_mode) in [
        ("START TRANSACTION READ ONLY", TransactionMode::ReadOnly),
        ("START TRANSACTION READ WRITE", TransactionMode::ReadWrite),
    ] {
        let ast = analyze(source).unwrap();
        let (TransactionActivity::StartOnly(start), None) = transaction(&ast) else {
            panic!("expected standalone START");
        };
        assert_eq!(start.access_mode(), Some(expected_mode));
        assert_eq!(start.span, ast.span);
    }

    let commit = analyze("COMMIT").unwrap();
    let rollback = analyze("ROLLBACK").unwrap();
    assert!(matches!(
        transaction(&commit),
        (TransactionActivity::EndOnly(EndTransactionCommand::Commit { .. }), None)
    ));
    assert!(matches!(
        transaction(&rollback),
        (
            TransactionActivity::EndOnly(EndTransactionCommand::Rollback { .. }),
            None
        )
    ));
}

#[test]
fn test_transaction_activity_start_body_commit_preserved_in_ast() {
    let ast = analyze("START TRANSACTION RETURN 1 COMMIT").unwrap();
    let (
        TransactionActivity::WithBody {
            start: Some(start),
            body,
            end: Some(EndTransactionCommand::Commit { span }),
            ..
        },
        None,
    ) = transaction(&ast)
    else {
        panic!("expected transaction body with START and COMMIT");
    };
    assert!(matches!(body.statements.first, Statement::Query(Query::Basic(_))));
    assert!(body.statements.continuations.is_empty());
    assert!(start.span.end_col < body.span.start_col);
    assert!(body.span.end_col < span.start_col);
    assert!(ast.single_statement().is_none());
}

#[test]
fn test_transaction_activity_body_rollback_preserved_in_ast() {
    let ast = analyze("RETURN 1 ROLLBACK").unwrap();
    assert!(matches!(
        transaction(&ast),
        (
            TransactionActivity::WithBody {
                start: None,
                end: Some(EndTransactionCommand::Rollback { .. }),
                ..
            },
            None
        )
    ));
    assert!(analyze("START TRANSACTION COMMIT").is_err());
    assert!(analyze("").is_err());
}

#[test]
fn test_write_transaction_activity_followed_by_close_preserves_both_nodes_and_intent() {
    let ast = analyze("START TRANSACTION MATCH (n) SET n.active = TRUE FINISH COMMIT SESSION CLOSE").unwrap();
    let (
        TransactionActivity::WithBody {
            end: Some(EndTransactionCommand::Commit { .. }),
            ..
        },
        Some(close),
    ) = transaction(&ast)
    else {
        panic!("expected transaction body with COMMIT and trailing SESSION CLOSE");
    };
    assert_eq!(close.span.end_col, ast.span.end_col);
    assert_eq!(ast.transaction_intent(), TransactionIntent::DataWrite);
}

#[test]
fn transaction_validation_rejects_conflicting_access_characteristics() {
    let source = "START TRANSACTION READ ONLY, READ WRITE";
    let ast = gql_rs::parse(source).expect("both characteristics should be preserved by the parser");
    let (TransactionActivity::StartOnly(start), None) = transaction(&ast) else {
        panic!("expected standalone START");
    };
    let [
        TransactionCharacteristic::AccessMode {
            mode: TransactionMode::ReadOnly,
            span: first,
        },
        TransactionCharacteristic::AccessMode {
            mode: TransactionMode::ReadWrite,
            span: second,
        },
    ] = start.characteristics.as_ref().unwrap().items.as_slice()
    else {
        panic!("expected both characteristics in source order");
    };
    assert_eq!(&source[first.start_col as usize..first.end_col as usize], "READ ONLY");
    assert_eq!(
        &source[second.start_col as usize..second.end_col as usize],
        "READ WRITE"
    );
    let error = gql_rs::analyze(source).expect_err("conflicting characteristics must fail validation");
    assert!(error.to_string().contains("Conflicting transaction access"), "{error}");
    let error = analyze("START TRANSACTION READ WRITE, READ WRITE").expect_err("duplicate access mode");
    assert!(error.to_string().contains("Duplicate transaction access"), "{error}");
}

#[test]
fn declared_access_mode_stays_separate_from_body_intent() {
    let unspecified = analyze("START TRANSACTION").unwrap();
    assert!(matches!(
        transaction(&unspecified),
        (
            TransactionActivity::StartOnly(StartTransactionCommand {
                characteristics: None,
                ..
            }),
            None
        )
    ));
    let read = analyze("START TRANSACTION READ WRITE RETURN 1 COMMIT").unwrap();
    assert_eq!(read.transaction_intent(), TransactionIntent::ReadOnly);
    for source in [
        "START TRANSACTION READ ONLY INSERT (n) FINISH COMMIT",
        "START TRANSACTION READ ONLY CREATE SCHEMA /sample COMMIT",
    ] {
        gql_rs::parse(source).expect(source);
        let error = analyze(source).expect_err(source);
        assert!(
            error
                .to_string()
                .contains("READ ONLY transaction body contains a write"),
            "{error}"
        );
    }

    let unresolved = analyze("START TRANSACTION READ ONLY CALL p() RETURN 1 COMMIT").unwrap();
    assert_eq!(unresolved.transaction_intent(), TransactionIntent::Unknown);
}
