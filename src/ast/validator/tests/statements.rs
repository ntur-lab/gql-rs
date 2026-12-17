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

use super::super::context::{SemanticContext, Symbol};
use super::super::program::validate_graph_expression;
use super::super::statements::*;
use crate::ast::model::*;
use crate::ast::validator::tests::common_tests::*;

fn validate_catalog_test_statement(statement: &CatalogStatement) -> Result<(), crate::GqlError> {
    validate_catalog_statement(statement, &mut SemanticContext::default()).map(|_| ())
}

#[test]
fn session_activity_enforces_nonempty_commands_and_set_before_reset() {
    use super::super::program::validate_session_activity;
    let set = SessionCommand::Set {
        clause: SessionSetClause::Schema {
            schema_reference: SchemaReference::Current,
            schema_span: span(),
        },
        span: span(),
    };
    let reset = SessionCommand::Reset {
        clause: reset(SessionResetTarget::Unspecified),
        span: span(),
    };
    for (commands, valid) in [
        (vec![], false),
        (vec![set.clone(), reset.clone()], true),
        (vec![reset.clone()], true),
        (vec![reset, set], false),
    ] {
        assert_eq!(
            validate_session_activity(&SessionActivity { commands, span: span() }).is_ok(),
            valid
        );
    }
}

#[test]
fn session_set_clause_validates_schema_timezone_graph_and_parameter() {
    assert!(
        validate_session_set_clause(&SessionSetClause::Schema {
            schema_reference: SchemaReference::Absolute {
                path: vec![" ".to_owned()]
            },
            schema_span: span(),
        })
        .is_err()
    );
    assert!(
        validate_session_set_clause(&SessionSetClause::TimeZone {
            value: " ".to_owned(),
            value_span: span()
        })
        .is_err()
    );
    assert!(
        validate_session_set_clause(&SessionSetClause::Graph {
            property_graph_keyword: false,
            graph_expression: graph_expression(GraphExpressionValue::NameOrVariable(String::new())),
        })
        .is_err()
    );

    let assignment = |name: &str, expression: Expression| {
        SessionSetClause::Parameter(Box::new(SessionSetParameterClause {
            parameter_name: SessionSetParameterName {
                if_not_exists: false,
                parameter: SessionParameterReference {
                    name: name.to_owned(),
                    span: span(),
                },
                span: span(),
            },
            declared_type: Some(SessionParameterType {
                value_type: ValueType::nullable(TypeSpec::integer()),
                marker: None,
                span: span(),
            }),
            initializer: SessionParameterInitializer::Value {
                expression,
                span: span(),
            },
            span: span(),
        }))
    };
    assert!(validate_session_set_clause(&assignment(" ", integer(1))).is_err());
    assert!(validate_session_set_clause(&assignment("value", string("not an integer"))).is_err());
    assert!(validate_session_set_clause(&assignment("value", integer(1))).is_ok());
}

#[test]
fn session_reset_parameter_requires_a_name() {
    let target = |name: &str| SessionResetTarget::Parameter {
        has_parameter_keyword: true,
        parameter: SessionParameterReference {
            name: name.to_owned(),
            span: span(),
        },
    };
    assert!(validate_session_reset_clause(&reset(target(" "))).is_err());
    assert!(validate_session_reset_clause(&reset(target("value"))).is_ok());

    for target in [
        SessionResetTarget::Unspecified,
        SessionResetTarget::Schema,
        SessionResetTarget::TimeZone,
        SessionResetTarget::Graph {
            property_graph_keyword: false,
        },
    ] {
        assert!(validate_session_reset_clause(&reset(target)).is_ok());
    }
}

#[test]
fn catalog_block_cannot_be_empty() {
    assert!(
        validate_catalog_statement_block(
            &CatalogStatementBlock { statements: vec![] },
            &mut SemanticContext::default()
        )
        .is_err()
    );
}

#[test]
fn catalog_names_validate_required_components() {
    assert!(validate_catalog_schema_name(&schema("", "main")).is_err());
    assert!(validate_catalog_schema_name(&schema("/catalog", "")).is_err());
    assert!(validate_catalog_schema_name(&schema("/catalog", "main")).is_ok());

    assert!(validate_catalog_object_name(&object(None, "")).is_err());
    assert!(validate_catalog_object_name(&object(Some(""), "graph")).is_err());
    assert!(validate_catalog_object_name(&object(Some("catalog"), "graph")).is_ok());
}

#[test]
fn graph_type_clauses_validate_references_and_nested_specs() {
    let open = CreateGraphTypeClause::Open(OpenGraphTypeClause {
        typed: false,
        property_graph_keyword: false,
        graph_keyword: true,
    });
    assert!(validate_create_graph_type_clause(&open, &SemanticContext::default()).is_ok());

    let empty_reference = CreateGraphTypeClause::Of(OfGraphTypeClause::TypedReference {
        typed: true,
        graph_type_reference: " ".to_string(),
    });
    assert!(validate_create_graph_type_clause(&empty_reference, &SemanticContext::default()).is_err());

    assert!(
        validate_graph_type_source_clause(
            &GraphTypeSourceClause::CopyOf {
                with_as_keyword: false,
                graph_type_reference: " ".to_string(),
            },
            &SemanticContext::default()
        )
        .is_err()
    );
    assert!(
        validate_graph_type_source_clause(
            &GraphTypeSourceClause::CopyOf {
                with_as_keyword: false,
                graph_type_reference: "base_type".to_string(),
            },
            &SemanticContext::default()
        )
        .is_ok()
    );

    let empty_nested = NestedGraphTypeSpecification {
        element_type_specifications: vec![],
        span: span(),
    };
    assert!(validate_nested_graph_type_specification(&empty_nested).is_err());
}

#[test]
fn catalog_property_requires_a_nonempty_name() {
    let properties = PropertyTypesSpecification {
        properties: vec![PropertyTypeSpecification {
            name: " ".to_owned(),
            marker: None,
            value_type: ValueType::nullable(TypeSpec::string()),
            span: span(),
        }],
        span: span(),
    };
    assert!(validate_property_types_specification(&properties).is_err());
}

#[test]
fn graph_expression_validation_uses_references_and_scope() {
    let empty = graph_expression(GraphExpressionValue::DelimitedName(String::new()));
    let name = graph_expression(GraphExpressionValue::DelimitedName("graph[name]".to_owned()));
    let current = graph_expression(GraphExpressionValue::Current { property: true });
    let variable = graph_expression(GraphExpressionValue::Object(ObjectExpression::Variable(variable("g"))));
    let scope = SemanticContext::default();
    assert!(validate_graph_expression(&empty, &scope).is_err());
    assert!(validate_graph_expression(&name, &scope).is_ok());
    assert!(validate_graph_expression(&current, &scope).is_ok());
    assert!(validate_graph_expression(&variable, &scope).is_err());
    let mut scope = scope;
    scope.bind("g", Symbol::new(None, None, &span()));
    assert!(validate_graph_expression(&variable, &scope).is_ok());
}

#[test]
fn catalog_create_graph_rejects_conflicting_modifiers() {
    let statement = CatalogStatement::CreateGraph(CreateGraph {
        or_replace: true,
        property_graph_keyword: false,
        if_not_exists: true,
        target: object(None, "social"),
        graph_type_clause: CreateGraphTypeClause::Open(OpenGraphTypeClause {
            typed: false,
            property_graph_keyword: false,
            graph_keyword: true,
        }),
        graph_source: None,
    });
    assert!(validate_catalog_test_statement(&statement).is_err());

    let graph_type = CatalogStatement::CreateGraphType(CreateGraphType {
        or_replace: true,
        property_graph_keyword: false,
        if_not_exists: true,
        target: object(None, "social_type"),
        source: GraphTypeSourceClause::CopyOf {
            with_as_keyword: false,
            graph_type_reference: "base".to_string(),
        },
    });
    assert!(validate_catalog_test_statement(&graph_type).is_err());
}

#[test]
fn yield_clause_validates_names_aliases_and_duplicates() {
    assert!(
        validate_yield_clause(&YieldClause {
            items: vec![],
            span: span(),
        })
        .is_err()
    );
    assert!(
        validate_yield_clause(&YieldClause {
            items: vec![yield_item("", None)],
            span: span(),
        })
        .is_err()
    );
    assert!(
        validate_yield_clause(&YieldClause {
            items: vec![yield_item("value", Some(""))],
            span: span(),
        })
        .is_err()
    );
    assert!(
        validate_yield_clause(&YieldClause {
            items: vec![yield_item("a", Some("value")), yield_item("b", Some("value"))],
            span: span(),
        })
        .is_err()
    );
    assert!(
        validate_yield_clause(&YieldClause {
            items: vec![yield_item("a", Some("one")), yield_item("b", Some("two"))],
            span: span(),
        })
        .is_ok()
    );
}

#[test]
fn explicit_next_propagates_yield_aliases() {
    assert!(crate::analyze("RETURN 1 AS source NEXT YIELD source AS projected RETURN projected").is_ok());
}
