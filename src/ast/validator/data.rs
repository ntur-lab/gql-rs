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

use super::*;

/// Function to validate an INSERT statement, ensuring that it contains valid path patterns and that the patterns adhere to the semantic rules of the language, such as starting and ending with a node and containing valid elements.
pub(super) fn validate_insert_statement(insert: &InsertStatement, scope: &mut SemanticContext) -> Result<(), GqlError> {
    if insert.patterns.is_empty() {
        return Err(validation_err(
            "INSERT must contain at least one path pattern".to_string(),
            Some(&insert.span.clone()),
        ));
    }

    for pattern in &insert.patterns {
        validate_insert_pattern(pattern, scope)?;
    }

    Ok(())
}

/// Function to validate a INSERT path pattern, ensuring that it is not empty, starts and ends with a node, and that all elements within the pattern are valid according to the semantic rules of the language.
pub(super) fn validate_insert_pattern(pattern: &PathPattern, scope: &mut SemanticContext) -> Result<(), GqlError> {
    let term_slices = path_pattern_term_slices(pattern);

    if term_slices.is_empty() {
        return Err(validation_err(
            "INSERT path pattern cannot be empty".to_string(),
            Some(&pattern.span.clone()),
        ));
    }

    if let Some(path_variable) = &pattern.variable {
        let trimmed = path_variable.trim();
        if trimmed.is_empty() {
            return Err(validation_err(
                "INSERT path variable cannot be empty".to_string(),
                Some(&pattern.span.clone()),
            ));
        }
        scope.bind_pattern(trimmed, Symbol::pattern(SymbolKind::Path, false, false, &pattern.span))?;
    }

    validate_path_mode_cycle_constraints(pattern)?;

    for term_elements in term_slices {
        if term_elements.is_empty() {
            return Err(validation_err(
                "INSERT path pattern cannot be empty".to_string(),
                Some(&pattern.span.clone()),
            ));
        }

        for (idx, element) in term_elements.iter().enumerate() {
            match element {
                PatternElement::Node(node) => {
                    validate_node(node, scope)?;
                }
                PatternElement::Edge(edge) => {
                    if idx == 0 && term_elements.len() > 1 {
                        return Err(validation_err(
                            "INSERT path pattern cannot start with an edge".to_string(),
                            Some(&pattern.span.clone()),
                        ));
                    }
                    if edge.quantifier.is_some() {
                        return Err(validation_err(
                            "INSERT edge patterns cannot be quantified",
                            Some(&edge.span),
                        ));
                    }
                    validate_edge(edge, scope)?;
                }
                _ => {
                    return Err(validation_err(
                        "INSERT requires a linear node and edge pattern",
                        Some(&pattern.span),
                    ));
                }
            }
        }

        if term_elements.len() > 1 && !matches!(term_elements.last(), Some(PatternElement::Node(_))) {
            return Err(validation_err(
                "INSERT path pattern must end with a node".to_string(),
                Some(&pattern.span.clone()),
            ));
        }
    }

    Ok(())
}

/// Function to validate Set operations, ensuring that the left and right branches of the operation produce compatible results in terms of arity, projected aliases, and column types, and that any specified LIMIT or ORDER BY clauses are valid according to the semantic rules of the language.
pub(super) fn validate_set_operation_query(
    set_op: &SetOperation,
    scope: &SemanticContext,
) -> Result<QueryOutput, GqlError> {
    require_read_only_query(&set_op.left, &set_op.span)?;
    require_read_only_query(&set_op.right, &set_op.span)?;

    let left_output = validate_query_output(&set_op.left, &mut scope.clone())?;
    let right_output = validate_query_output(&set_op.right, &mut scope.clone())?;
    let (Some(left), Some(right)) = (left_output.columns, right_output.columns) else {
        return Err(validation_err(
            "Set operation branches must terminate with RETURN, not FINISH",
            Some(&set_op.span),
        ));
    };
    if left.len() != right.len() {
        return Err(validation_err(
            format!(
                "Set operation branches must project the same number of columns (left={}, right={})",
                left.len(),
                right.len()
            ),
            Some(&set_op.span),
        ));
    }

    if left.iter().chain(&right).all(|column| column.explicit_alias)
        && left.iter().zip(&right).any(|(left, right)| left.names != right.names)
    {
        let aliases = |columns: &[OutputColumn]| {
            columns
                .iter()
                .flat_map(|column| column.names.iter().cloned())
                .collect::<Vec<_>>()
        };
        return Err(validation_err(
            format!(
                "Set operation branches must expose compatible projected aliases (left={:?}, right={:?})",
                aliases(&left),
                aliases(&right)
            ),
            Some(&set_op.span),
        ));
    }

    let mut columns = Vec::with_capacity(left.len());
    for (index, (left, right)) in left.into_iter().zip(right).enumerate() {
        let data_type = match (&left.symbol.data_type, &right.symbol.data_type) {
            (Some(left), Some(right)) => {
                if !are_set_operation_column_types_compatible(left, right) {
                    return Err(validation_err(
                        format!(
                            "Set operation column {} has incompatible types: {} vs {}",
                            index + 1,
                            type_name(left),
                            type_name(right)
                        ),
                        Some(&set_op.span),
                    ));
                }
                merge_array_element_types(left, right)
            }
            _ => None,
        };
        let nullable = match (left.symbol.nullable, right.symbol.nullable) {
            (Some(false), Some(false)) => Some(false),
            (Some(true), _) | (_, Some(true)) => Some(true),
            _ => None,
        };
        columns.push(OutputColumn {
            names: left.names,
            symbol: Symbol::new(data_type, nullable, &left.symbol.span),
            explicit_alias: left.explicit_alias,
        });
    }

    let output = QueryOutput::projected(columns);
    if let Some(limit_clause) = &set_op.limit_clause {
        validate_limit_clause(limit_clause)?;
    }
    if let Some(order_clause) = &set_op.order_clause {
        validate_typed_order_clause(order_clause, &output.bindings)?;
    }
    Ok(output)
}

/// Helper function to determine if two column types are compatible for set operations, following the rules of the language which allow for certain implicit conversions and compatibility between types, such as allowing ANY to be compatible with any type, and allowing compatible scalar types to be considered compatible for set operations.
pub(super) fn are_set_operation_column_types_compatible(left: &TypeSpec, right: &TypeSpec) -> bool {
    if matches!(left, TypeSpec::Any) || matches!(right, TypeSpec::Any) {
        return true;
    }

    if are_comparison_types_compatible(left, right) {
        return true;
    }

    match (left, right) {
        (TypeSpec::List { element_type: l, .. }, TypeSpec::List { element_type: r, .. }) => {
            are_set_operation_column_types_compatible(&l.base, &r.base)
        }
        (TypeSpec::Union { members }, other) | (other, TypeSpec::Union { members }) => members
            .iter()
            .all(|m| are_set_operation_column_types_compatible(m, other)),
        _ => false,
    }
}

/// Function to validate REMOVE items, ensuring that any variables referenced in the REMOVE clause are properly declared and that the structure of the REMOVE items adheres to the semantic rules of the language.
pub(super) fn validate_remove_items(items: &[RemoveItem], scope: &SemanticContext) -> Result<(), GqlError> {
    for item in items {
        validate_remove_item(item, scope)?;
    }
    Ok(())
}

/// Function to validate a single REMOVE item, ensuring that any variables referenced in the REMOVE clause are properly declared and that the structure of the REMOVE item adheres to the semantic rules of the language.
pub(super) fn validate_remove_item(item: &RemoveItem, scope: &SemanticContext) -> Result<(), GqlError> {
    match item {
        RemoveItem::Property { property, span } => {
            validate_mutation_target(&property.object, scope, "REMOVE property", span)
        }
        RemoveItem::Label { variable, labels, span } => {
            validate_mutation_target(variable, scope, "REMOVE label", span)?;
            scope.validate(labels)
        }
        RemoveItem::Variable { name: variable, span } => validate_mutation_target(variable, scope, "REMOVE variable", span),
    }
}

/// Function to validate SET items, ensuring that any variables referenced in the SET clause are properly declared, that the expressions being assigned are valid, and that the structure of the SET items adheres to the semantic rules of the language.
pub(super) fn validate_set_items(items: &[SetItem], scope: &SemanticContext) -> Result<(), GqlError> {
    for item in items {
        validate_set_item(item, scope)?;
    }
    Ok(())
}

/// Function to validate a single SET item, ensuring that any variables referenced in the SET clause are properly declared, that the expressions being assigned are valid, and that the structure of the SET item adheres to the semantic rules of the language. This includes validating property assignments, variable assignments, and label assignments, and ensuring that the assigned expressions are compatible with the expected types for their targets.
pub(super) fn validate_set_item(item: &SetItem, scope: &SemanticContext) -> Result<(), GqlError> {
    match item {
        SetItem::Property { property, value, span } => {
            validate_mutation_target(&property.object, scope, "SET property", span)?;
            scope.validate(value)?;

            if let Some(value_type) = scope.infer(value)
                && matches!(value_type, TypeSpec::BindingTable { .. } | TypeSpec::Graph { .. })
            {
                return Err(validation_err(
                    "SET property cannot assign binding-table/graph values".to_string(),
                    Some(&span.clone()),
                ));
            }

            Ok(())
        }
        SetItem::Label { variable, labels, span } => {
            validate_mutation_target(variable, scope, "SET label", span)?;
            scope.validate(labels)?;

            if let Some(label_type) = scope.infer(labels)
                && !is_string_like_type(&label_type)
                && !matches!(label_type, TypeSpec::Any | TypeSpec::List { .. })
            {
                return Err(validation_err(
                    "SET label expects string-like or list-like expression".to_string(),
                    Some(&span.clone()),
                ));
            }

            Ok(())
        }
        SetItem::Variable { variable, value, span } => {
            validate_mutation_target(variable, scope, "SET variable", span)?;
            scope.validate(value)?;

            if let Some(value_type) = scope.infer(value)
                && matches!(value_type, TypeSpec::BindingTable { .. })
            {
                return Err(validation_err(
                    "SET variable cannot assign binding-table values".to_string(),
                    Some(&span.clone()),
                ));
            }

            Ok(())
        }
    }
}

fn validate_mutation_target(name: &str, scope: &SemanticContext, operation: &str, span: &Span) -> Result<(), GqlError> {
    let Some(symbol) = scope.get(name) else {
        return if name.starts_with('$') {
            Ok(())
        } else {
            Err(validation_err(
                format!("Variable {name} not declared in {operation}"),
                Some(span),
            ))
        };
    };
    if let Some(data_type) = &symbol.data_type
        && !can_be_element(data_type)
    {
        return Err(validation_err(
            format!(
                "{operation} target '{name}' must be a node or edge, got {}",
                type_name(data_type)
            ),
            Some(span),
        ));
    }
    Ok(())
}

pub(super) fn can_be_element(data_type: &TypeSpec) -> bool {
    match data_type {
        TypeSpec::Any | TypeSpec::Node { .. } | TypeSpec::Edge { .. } => true,
        TypeSpec::Union { members } => members.iter().any(can_be_element),
        _ => false,
    }
}

/// Helper functions to infer the arity, projected aliases, and column types of a query's result set, which are used for validating set operations and procedure call projections. These functions analyze the structure of the query and its result statements to determine the characteristics of the projected output.
pub(super) fn check_no_aggregates_in_where(expression: &Expression) -> Result<(), GqlError> {
    match expression {
        Expression::FunctionCall(func) => {
            if is_builtin_aggregate(&func.name) {
                return Err(validation_err(
                    format!("Aggregate function '{}' is not allowed in a WHERE clause.", func.name),
                    Some(&func.span.clone()),
                ));
            }
            for arg in &func.arguments {
                check_no_aggregates_in_where(arg)?;
            }
        }
        Expression::Binary(binary) => {
            check_no_aggregates_in_where(&binary.left)?;
            check_no_aggregates_in_where(&binary.right)?;
        }
        Expression::Unary(unary) => {
            check_no_aggregates_in_where(&unary.expression)?;
        }
        Expression::IsPredicate(pred) => {
            check_no_aggregates_in_where(&pred.expression)?;
        }
        Expression::Graph(_) | Expression::BindingTable(_) => {
            if let Some(operand) = expression.object_operand() {
                check_no_aggregates_in_where(operand)?;
            }
        }
        _ => {}
    }
    Ok(())
}
