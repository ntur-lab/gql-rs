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
use super::super::data::*;
use super::super::statements::validate_query_output;
use crate::ast::model::*;
use crate::ast::validator::tests::common_tests::*;

#[test]
fn insert_requires_at_least_one_pattern() {
    let insert = InsertStatement {
        patterns: vec![],
        span: span(),
    };

    assert!(validate_insert_statement(&insert, &mut SemanticContext::default()).is_err());
}

#[test]
fn insert_registers_path_and_element_variables() {
    let mut pattern = path(vec![
        PatternElement::Node(node(Some("a"))),
        PatternElement::Edge(edge(Some("e"))),
        PatternElement::Node(node(Some("b"))),
    ]);
    pattern.variable = Some("p".to_string());

    let insert = InsertStatement {
        patterns: vec![pattern],
        span: span(),
    };
    let mut declared = SemanticContext::default();

    assert!(validate_insert_statement(&insert, &mut declared).is_ok());
    for expected in ["p", "a", "e", "b"] {
        assert!(declared.names().contains(expected));
    }
}

#[test]
fn insert_rejects_empty_path_variable_and_invalid_shape() {
    let mut empty_variable = path(vec![PatternElement::Node(node(Some("n")))]);
    empty_variable.variable = Some(" ".to_string());
    assert!(validate_insert_pattern(&empty_variable, &mut SemanticContext::default()).is_err());

    let starts_with_edge = path(vec![
        PatternElement::Edge(edge(Some("e"))),
        PatternElement::Node(node(Some("n"))),
    ]);
    assert!(validate_insert_pattern(&starts_with_edge, &mut SemanticContext::default()).is_err());

    let ends_with_edge = path(vec![
        PatternElement::Node(node(Some("n"))),
        PatternElement::Edge(edge(Some("e"))),
    ]);
    assert!(validate_insert_pattern(&ends_with_edge, &mut SemanticContext::default()).is_err());
}

#[test]
fn return_finish_and_wildcard_expose_distinct_schemas() {
    let mut scope = SemanticContext::default();
    let query = basic_query(return_result(vec![
        (integer(1), Some("one")),
        (string("two"), Some("two")),
    ]));
    let output = validate_query_output(&query, &mut scope).unwrap();
    let columns = output.columns.unwrap();
    assert_eq!(columns.len(), 2);
    assert_eq!(columns[0].names, ["one"]);
    assert_eq!(columns[0].symbol.data_type, Some(TypeSpec::integer()));
    assert_eq!(columns[1].names, ["two"]);
    assert_eq!(columns[1].symbol.data_type, Some(TypeSpec::string()));

    let finish = basic_query(PrimitiveResultStatement::Finish { span: span() });
    let output = validate_query_output(&finish, &mut scope).unwrap();
    assert!(output.names_complete && output.columns.is_none());

    let unnamed = basic_query(return_result(vec![(integer(1), None)]));
    let output = validate_query_output(&unnamed, &mut scope).unwrap();
    assert!(!output.names_complete);
    assert_eq!(output.columns.unwrap().len(), 1);
}

#[test]
fn set_operation_projection_promotes_compatible_column_types() {
    let left = basic_query(return_result(vec![(integer(1), Some("value"))]));
    let right = basic_query(return_result(vec![(
        Expression::Literal(Literal::Float(2.0)),
        Some("value"),
    )]));
    let output = validate_set_operation_query(&set_operation(left, right), &SemanticContext::default()).unwrap();
    assert_eq!(output.bindings.get("value").unwrap().data_type, Some(TypeSpec::float()));
}

#[test]
fn wildcard_arity_comes_from_visible_symbols() {
    let wildcard = basic_query(PrimitiveResultStatement::Return {
        return_clause: ReturnClause {
            distinct: DistinctQualifier::None,
            projection: ReturnProjection::Wildcard,
            span: span(),
        },
        group_clause: None,
        page_clause: None,
        span: span(),
    });
    let explicit = basic_query(return_result(vec![(integer(1), Some("value"))]));
    let operation = set_operation(wildcard, explicit);

    let mut scope = SemanticContext::default();
    assert!(validate_set_operation_query(&operation, &scope).is_err());
    scope.bind("value", Symbol::new(Some(TypeSpec::integer()), None, &span()));
    assert!(validate_set_operation_query(&operation, &scope).is_ok());
}

#[test]
fn validate_set_operation_rejects_finish_arity_alias_and_type_mismatches() {
    let finish = basic_query(PrimitiveResultStatement::Finish { span: span() });
    let one_column = basic_query(return_result(vec![(integer(1), Some("value"))]));
    assert!(
        validate_set_operation_query(&set_operation(finish, one_column.clone()), &SemanticContext::default(),).is_err()
    );

    let two_columns = basic_query(return_result(vec![
        (integer(1), Some("value")),
        (integer(2), Some("other")),
    ]));
    assert!(
        validate_set_operation_query(
            &set_operation(one_column.clone(), two_columns),
            &SemanticContext::default(),
        )
        .is_err()
    );

    let different_alias = basic_query(return_result(vec![(integer(1), Some("other"))]));
    assert!(
        validate_set_operation_query(
            &set_operation(one_column.clone(), different_alias),
            &SemanticContext::default(),
        )
        .is_err()
    );

    let incompatible_type = basic_query(return_result(vec![(
        Expression::Literal(Literal::Boolean(true)),
        Some("value"),
    )]));
    assert!(
        validate_set_operation_query(
            &set_operation(one_column, incompatible_type),
            &SemanticContext::default(),
        )
        .is_err()
    );
}

#[test]
fn set_operation_type_compatibility_covers_any_list_and_union() {
    assert!(are_set_operation_column_types_compatible(
        &TypeSpec::Any,
        &TypeSpec::Graph { graph_type_spec: None },
    ));
    assert!(are_set_operation_column_types_compatible(
        &TypeSpec::integer(),
        &TypeSpec::Float {
            size: FloatSize::Double
        },
    ));
    assert!(are_set_operation_column_types_compatible(
        &TypeSpec::list_of(TypeSpec::integer()),
        &TypeSpec::list_of(TypeSpec::Float {
            size: FloatSize::Double
        }),
    ));
    assert!(are_set_operation_column_types_compatible(
        &TypeSpec::Union {
            members: vec![
                TypeSpec::integer(),
                TypeSpec::Float {
                    size: FloatSize::Double
                }
            ],
        },
        &TypeSpec::integer(),
    ));
    assert!(!are_set_operation_column_types_compatible(
        &TypeSpec::Boolean,
        &TypeSpec::Graph { graph_type_spec: None },
    ));
}

#[test]
fn remove_item_validates_property_label_and_variable_scope() {
    let mut declared = SemanticContext::default();
    declared.bind("n", Symbol::new(None, None, &span()));

    let valid_property = RemoveItem::Property {
        property: PropertyAccess {
            object: "n".to_string(),
            property: "temporary".to_string(),
            span: span(),
        },
        span: span(),
    };
    assert!(validate_remove_item(&valid_property, &declared).is_ok());

    let unknown_property = RemoveItem::Property {
        property: PropertyAccess {
            object: "missing".to_string(),
            property: "temporary".to_string(),
            span: span(),
        },
        span: span(),
    };
    assert!(validate_remove_item(&unknown_property, &declared).is_err());

    let valid_label = RemoveItem::Label {
        variable: "n".to_string(),
        labels: string("Deprecated"),
        span: span(),
    };
    assert!(validate_remove_item(&valid_label, &declared).is_ok());

    let unknown_variable = RemoveItem::Variable {
        name: "missing".to_string(),
        span: span(),
    };
    assert!(validate_remove_item(&unknown_variable, &declared).is_err());

    let dynamic_variable = RemoveItem::Variable {
        name: "$dynamic".to_string(),
        span: span(),
    };
    assert!(validate_remove_item(&dynamic_variable, &declared).is_ok());
}

#[test]
fn set_item_validates_all_target_variants() {
    let mut declared = SemanticContext::default();
    declared.bind("n", Symbol::new(None, None, &span()));

    let property_item = SetItem::Property {
        property: PropertyAccess {
            object: "n".to_string(),
            property: "age".to_string(),
            span: span(),
        },
        value: integer(42),
        span: span(),
    };
    assert!(validate_set_item(&property_item, &declared).is_ok());

    let unknown_property = SetItem::Property {
        property: PropertyAccess {
            object: "missing".to_string(),
            property: "age".to_string(),
            span: span(),
        },
        value: integer(42),
        span: span(),
    };
    assert!(validate_set_item(&unknown_property, &declared).is_err());

    let valid_label = SetItem::Label {
        variable: "n".to_string(),
        labels: string("Employee"),
        span: span(),
    };
    assert!(validate_set_item(&valid_label, &declared).is_ok());

    let invalid_label_type = SetItem::Label {
        variable: "n".to_string(),
        labels: integer(1),
        span: span(),
    };
    assert!(validate_set_item(&invalid_label_type, &declared).is_err());

    let valid_variable = SetItem::Variable {
        variable: "n".to_string(),
        value: integer(1),
        span: span(),
    };
    assert!(validate_set_item(&valid_variable, &declared).is_ok());

    let unknown_variable = SetItem::Variable {
        variable: "missing".to_string(),
        value: integer(1),
        span: span(),
    };
    assert!(validate_set_item(&unknown_variable, &declared).is_err());
}

#[test]
fn aggregate_detection_in_where_traverses_nested_expressions() {
    assert!(check_no_aggregates_in_where(&integer(1)).is_ok());
    assert!(check_no_aggregates_in_where(&function("LOWER", vec![string("A")])).is_ok());
    assert!(check_no_aggregates_in_where(&function("SUM", vec![integer(1)])).is_err());

    let nested_binary = Expression::Binary(BinaryExpression {
        left: Box::new(integer(1)),
        operator: Operator::GreaterThan,
        right: Box::new(function("COUNT", vec![integer(1)])),
        span: span(),
    });
    assert!(check_no_aggregates_in_where(&nested_binary).is_err());

    let nested_unary = Expression::Unary(UnaryExpression {
        operator: Operator::Not,
        expression: Box::new(function("AVG", vec![integer(1)])),
        span: span(),
    });
    assert!(check_no_aggregates_in_where(&nested_unary).is_err());

    let nested_predicate = Expression::IsPredicate(IsPredicateExpression {
        expression: Box::new(function("MAX", vec![integer(1)])),
        negated: false,
        predicate: IsPredicateKind::Null,
        span: span(),
    });
    assert!(check_no_aggregates_in_where(&nested_predicate).is_err());
}
