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

pub(super) fn validate_session_activity(activity: &SessionActivity) -> Result<(), GqlError> {
    if activity.commands.is_empty() {
        return Err(validation_err("Session activity must contain a command", Some(&activity.span)));
    }

    let mut saw_reset = false;
    for command in &activity.commands {
        match command {
            SessionCommand::Set { clause, span } => {
                if saw_reset {
                    return Err(validation_err("SESSION SET cannot follow SESSION RESET", Some(span)));
                }
                validate_session_set_clause(clause)?;
            }
            SessionCommand::Reset { clause, .. } => {
                saw_reset = true;
                if let Some(clause) = clause {
                    validate_session_reset_clause(clause)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate_procedure_body(
    body: &ProcedureBody,
    outer_scope: &HashSet<String>,
) -> Result<HashSet<String>, GqlError> {
    let mut scope = outer_scope.clone();
    let mut local_names = HashSet::new();
    let mut local_types = HashMap::new();
    for definition in &body.definitions {
        let (name, span) = match definition {
            BindingVariableDefinition::Graph(definition) => {
                validate_graph_value(&definition.initializer, &scope, &local_types, false)?;
                (&definition.name, &definition.span)
            }
            BindingVariableDefinition::BindingTable(definition) => {
                validate_binding_table_expression(&definition.initializer, &scope, &local_types, false)?;
                (&definition.name, &definition.span)
            }
            BindingVariableDefinition::Value(definition) => {
                match &definition.initializer {
                    ValueInitializer::Expression(expression) => {
                        validate_expression_with_types(expression, &scope, &local_types)?;
                        if let Some(declared) = &definition.declared_type {
                            validate_initializer_type(
                                &format!("VALUE variable '{}'", definition.name),
                                expression, &declared.value_type, &declared.span, &scope, &local_types,
                            )?;
                        }
                    }
                    ValueInitializer::Graph(expression) => validate_graph_value(expression, &scope, &local_types, false)?,
                    ValueInitializer::BindingTable(expression) => validate_binding_table_expression(expression, &scope, &local_types, false)?,
                }
                (&definition.name, &definition.span)
            }
        };

        if name.trim().is_empty() || !local_names.insert(name) {
            return Err(validation_err(format!("Invalid or duplicate binding variable '{name}'"), Some(span)));
        }
        if let BindingVariableDefinition::Value(definition) = definition {
            let value_type = definition.declared_type.as_ref().map(|declared| declared.value_type.base.clone());
            let value_type = value_type.or_else(|| match &definition.initializer {
                ValueInitializer::Expression(expression) => infer_expression_type(expression, &local_types, Some(&scope)),
                _ => None,
            });
            if let Some(value_type) = value_type {
                local_types.insert(name.clone(), value_type);
            }
        }
        scope.insert(name.clone());
    }

    let block = &body.statements;
    let mut previous = &block.first;
    let mut output = validate_statement_output(previous, &mut scope)?;

    for continuation in &block.continuations {
        if projects_result(previous) {
            scope.clone_from(&output);
        }
        if let Some(yield_clause) = &continuation.yield_clause {
            validate_yield_clause(yield_clause)?;

            if has_known_output_columns(previous) {
                for item in &yield_clause.items {
                    let column = item.column_name.trim();
                    if !output.contains(column) {
                        return Err(validation_err(
                            format!("NEXT YIELD column '{column}' is absent from the previous result"),
                            Some(&item.span),
                        ));
                    }
                }
            }

            scope.extend(yield_clause.items.iter().map(|item| {
                item.alias.as_deref().unwrap_or(&item.column_name).trim().to_owned()
            }));
        }

        previous = &continuation.statement;
        output = validate_statement_output(previous, &mut scope)?;
    }

    Ok(output)
}


fn has_known_output_columns(statement: &Statement) -> bool {
    match statement {
        Statement::Query(Query::Basic(query)) => match &query.result_statement {
            None | Some(PrimitiveResultStatement::Finish { .. }) => true,
            Some(PrimitiveResultStatement::Return { return_clause, .. }) => {
                match &return_clause.projection {
                    ReturnProjection::Items(items) => items.iter().all(|item| {
                        item.alias.as_ref().is_some_and(|alias| !alias.trim().is_empty())
                            || matches!(&item.expression, Expression::Variable { .. })
                            || item.expression.object_name_or_variable().is_some()
                            || matches!(item.expression.object_operand(), Some(Expression::Variable { .. }))
                    }),
                    ReturnProjection::Wildcard => false,
                }
            }
        },
        Statement::Query(Query::Nested(query)) => {
            has_known_output_columns(query.body.statements.last())
        }
        Statement::Nested(body) => has_known_output_columns(body.statements.last()),
        Statement::Focused(focused) => has_known_output_columns(&focused.statement),
        _ => false,
    }
}

fn validate_statement_output(statement: &Statement, scope: &mut HashSet<String>) -> Result<HashSet<String>, GqlError> {
    match statement {
        Statement::Query(query) => validate_query_output(query, scope),
        Statement::Nested(body) => validate_procedure_body(body, scope),
        Statement::Focused(focused) => {
            validate_graph_expression(&focused.graph_expression, scope)?;
            validate_statement_output(&focused.statement, scope)
        }
        _ => {
            validate_statement(statement, scope)?;
            Ok(HashSet::new())
        }
    }
}

pub(super) fn validate_graph_expression(expression: &GraphExpression, scope: &HashSet<String>) -> Result<(), GqlError> {
    validate_graph_value(expression, scope, &HashMap::new(), false)
}

pub(super) fn validate_graph_value(
    graph: &GraphExpression,
    scope: &HashSet<String>,
    types: &HashMap<String, TypeSpec>,
    require_binding: bool,
) -> Result<(), GqlError> {
    match &graph.value {
        GraphExpressionValue::Object(object) => validate_expression_with_types(object.expression(), scope, types),
        GraphExpressionValue::Catalog(reference) => validate_object_reference(reference),
        GraphExpressionValue::DelimitedName(name) | GraphExpressionValue::Parameter(name) => {
            validate_object_name(name, &graph.span)
        }
        GraphExpressionValue::NameOrVariable(name) => {
            validate_object_name_or_binding(name, &graph.span, scope, types, require_binding)
        }
        GraphExpressionValue::Home { .. } | GraphExpressionValue::Current { .. } => Ok(()),
    }
}

pub(super) fn validate_binding_table_expression(
    table: &BindingTableExpression,
    scope: &HashSet<String>,
    types: &HashMap<String, TypeSpec>,
    require_binding: bool,
) -> Result<(), GqlError> {
    match &table.value {
        BindingTableExpressionValue::Object(object) => validate_expression_with_types(object.expression(), scope, types),
        BindingTableExpressionValue::Query(query) => {
            require_read_only_query(query, &table.span)?;
            validate_query(query, &mut scope.clone())
        }
        BindingTableExpressionValue::Catalog(reference) => validate_object_reference(reference),
        BindingTableExpressionValue::DelimitedName(name) | BindingTableExpressionValue::Parameter(name) => {
            validate_object_name(name, &table.span)
        }
        BindingTableExpressionValue::NameOrVariable(name) => {
            validate_object_name_or_binding(name, &table.span, scope, types, require_binding)
        }
    }
}

fn validate_object_reference(reference: &CatalogObjectReference) -> Result<(), GqlError> {
    validate_object_name(&reference.name, &reference.span)?;
    for segment in &reference.parent {
        validate_object_name(segment, &reference.span)?;
    }
    Ok(())
}

fn validate_object_name(name: &str, span: &Span) -> Result<(), GqlError> {
    if name.trim().is_empty() {
        return Err(validation_err("Object name cannot be empty", Some(span)));
    }
    Ok(())
}

fn validate_object_name_or_binding(
    name: &str,
    span: &Span,
    scope: &HashSet<String>,
    types: &HashMap<String, TypeSpec>,
    require_binding: bool,
) -> Result<(), GqlError> {
    validate_object_name(name, span)?;
    if require_binding && !scope.contains(name) && !types.contains_key(name) {
        return Err(validation_err(format!("Unknown variable '{name}'"), Some(span)));
    }
    Ok(())
}
