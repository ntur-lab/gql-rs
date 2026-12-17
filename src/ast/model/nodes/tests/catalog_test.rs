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

use crate::ast::*;

fn span() -> Span {
    Span {
        start_line: 1,
        start_col: 1,
        end_line: 1,
        end_col: 1,
    }
}

fn read_only_query_statement() -> Statement {
    Statement::Query(Query::Basic(QueryClauses {
        pipeline: vec![QueryClause::Let(LetStatement {
            variable_definitions: vec![],
            span: span(),
        })],
        result_statement: Some(PrimitiveResultStatement::Finish { span: span() }),
        span: span(),
    }))
}

fn write_data_statement() -> Statement {
    Statement::Query(Query::Basic(QueryClauses {
        pipeline: vec![QueryClause::Set(SetStatement {
            items: vec![],
            span: span(),
        })],
        result_statement: None,
        span: span(),
    }))
}

#[test]
fn statement_transaction_intent_and_requires_write_tx_cover_all_variants() {
    let read_only_query = read_only_query_statement();
    let write_data = write_data_statement();
    let focused_statement = Statement::Focused(FocusedStatement {
        graph_expression: GraphExpression {
            value: crate::ast::GraphExpressionValue::NameOrVariable("social".to_owned()),
            span: span(),
        },
        statement: Box::new(write_data_statement()),
        span: span(),
    });
    let let_statement = Statement::Let(LetStatement {
        variable_definitions: vec![],
        span: span(),
    });
    let catalog_statement = Statement::Catalog(CatalogStatementBlock {
        statements: vec![CatalogStatement::DropSchema(DropSchema {
            if_exists: false,
            target: CatalogSchemaName {
                absolute_directory_path: "/".to_owned(),
                schema_name: "test".to_owned(),
                span: span(),
            },
        })],
    });

    assert_eq!(read_only_query.transaction_intent(), TransactionIntent::ReadOnly);
    assert!(!read_only_query.requires_write_tx());

    assert_eq!(write_data.transaction_intent(), TransactionIntent::DataWrite);
    assert!(write_data.requires_write_tx());

    assert_eq!(focused_statement.transaction_intent(), TransactionIntent::DataWrite);
    assert!(focused_statement.requires_write_tx());

    assert_eq!(let_statement.transaction_intent(), TransactionIntent::ReadOnly);
    assert!(!let_statement.requires_write_tx());

    assert_eq!(catalog_statement.transaction_intent(), TransactionIntent::CatalogWrite);
    assert!(catalog_statement.requires_write_tx());
}
