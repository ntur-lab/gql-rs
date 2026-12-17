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
        return Err(validation_err(
            "Session activity must contain a command",
            Some(&activity.span),
        ));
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
                validate_session_reset_clause(clause)?;
            }
        }
    }
    Ok(())
}

pub(super) fn validate_transaction_activity(activity: &TransactionActivity) -> Result<(), GqlError> {
    match activity {
        TransactionActivity::StartOnly(start) => validate_transaction_characteristics(start).map(|_| ()),
        TransactionActivity::EndOnly(_) => Ok(()),
        TransactionActivity::WithBody { start, body, .. } => {
            let access = match start {
                Some(start) => validate_transaction_characteristics(start)?,
                None => None,
            };
            validate_procedure_body(body, &SemanticContext::default())?;
            if let Some((TransactionMode::ReadOnly, span)) = access
                && body.transaction_intent().has_known_write()
            {
                return Err(validation_err(
                    "READ ONLY transaction body contains a write",
                    Some(span),
                ));
            }
            Ok(())
        }
    }
}

fn validate_transaction_characteristics(
    start: &StartTransactionCommand,
) -> Result<Option<(TransactionMode, &Span)>, GqlError> {
    let Some(characteristics) = &start.characteristics else {
        return Ok(None);
    };
    if characteristics.items.is_empty() {
        return Err(validation_err(
            "Transaction characteristics cannot be empty",
            Some(&characteristics.span),
        ));
    }

    let mut access_mode = None;
    for item in &characteristics.items {
        let TransactionCharacteristic::AccessMode { mode, span } = item;
        if let Some((previous, _)) = access_mode {
            let message = if previous == *mode {
                "Duplicate transaction access mode"
            } else {
                "Conflicting transaction access modes"
            };
            return Err(validation_err(message, Some(span)));
        }
        access_mode = Some((*mode, span));
    }
    Ok(access_mode)
}

pub(super) fn validate_procedure_body(
    body: &ProcedureBody,
    outer_scope: &SemanticContext,
) -> Result<QueryOutput, GqlError> {
    let mut scope = outer_scope.clone();
    let mut local_names = HashSet::new();
    for definition in &body.definitions {
        let (name, span, symbol) = match definition {
            BindingVariableDefinition::Graph(definition) => {
                validate_graph_expression(&definition.initializer, &scope)?;
                let symbol = definition.declared_type.as_ref().map_or_else(
                    || Symbol::new(Some(TypeSpec::Graph { graph_type_spec: None }), None, &definition.span),
                    |declared| Symbol::declared(&declared.value_type, &declared.span),
                );
                (&definition.name, &definition.span, symbol)
            }
            BindingVariableDefinition::BindingTable(definition) => {
                validate_binding_table_expression(&definition.initializer, &scope, false)?;
                let symbol = definition.declared_type.as_ref().map_or_else(
                    || Symbol::new(Some(TypeSpec::binding_table()), None, &definition.span),
                    |declared| Symbol::declared(&declared.value_type, &declared.span),
                );
                (&definition.name, &definition.span, symbol)
            }
            BindingVariableDefinition::Value(definition) => {
                let inferred = match &definition.initializer {
                    ValueInitializer::Expression(expression) => {
                        scope.validate(expression)?;
                        if let Some(declared) = &definition.declared_type {
                            validate_initializer_type(
                                &format!("VALUE variable '{}'", definition.name),
                                expression,
                                &declared.value_type,
                                &declared.span,
                                scope.names(),
                                scope.types(),
                            )?;
                        }
                        scope.expression_symbol(expression, &definition.span)
                    }
                    ValueInitializer::Graph(expression) => {
                        validate_graph_expression(expression, &scope)?;
                        Symbol::new(Some(TypeSpec::Graph { graph_type_spec: None }), None, &definition.span)
                    }
                    ValueInitializer::BindingTable(expression) => {
                        validate_binding_table_expression(expression, &scope, false)?;
                        Symbol::new(Some(TypeSpec::binding_table()), None, &definition.span)
                    }
                };
                let symbol = definition.declared_type.as_ref().map_or(inferred, |declared| {
                    Symbol::declared(&declared.value_type, &declared.span)
                });
                (&definition.name, &definition.span, symbol)
            }
        };

        if name.trim().is_empty() || !local_names.insert(name.trim()) {
            return Err(validation_err(
                format!("Invalid or duplicate binding variable '{name}'"),
                Some(span),
            ));
        }
        scope.bind(name.trim(), symbol);
    }

    let block = &body.statements;
    let mut output = validate_statement_output(&block.first, &mut scope)?;
    for continuation in &block.continuations {
        if output.replaces_scope {
            scope = output.bindings.clone();
        }
        if let Some(yield_clause) = &continuation.yield_clause {
            validate_yield_clause(yield_clause)?;
            let mut selected = SemanticContext::default();
            for item in &yield_clause.items {
                let column = item.column_name.trim();
                let mut symbol = match output.bindings.get(column) {
                    Some(symbol) => symbol.clone(),
                    None if output.names_complete => {
                        return Err(validation_err(
                            format!("NEXT YIELD column '{column}' is absent from the previous result"),
                            Some(&item.column_span),
                        ));
                    }
                    None => Symbol::new(None, None, &item.span),
                };
                let name = item.alias.as_deref().unwrap_or(column).trim();
                symbol.span = item.alias_span.as_ref().unwrap_or(&item.column_span).clone();
                selected.bind(name, symbol);
            }
            if output.replaces_scope {
                scope = selected;
            } else {
                scope.import(&selected);
            }
        }

        output = validate_statement_output(&continuation.statement, &mut scope)?;
    }
    Ok(output)
}

fn validate_statement_output(statement: &Statement, scope: &mut SemanticContext) -> Result<QueryOutput, GqlError> {
    match statement {
        Statement::Query(query) => validate_query_output(query, scope),
        Statement::Nested(body) => validate_procedure_body(body, scope),
        Statement::Focused(focused) => {
            validate_graph_expression(&focused.graph_expression, scope)?;
            validate_statement_output(&focused.statement, scope)
        }
        Statement::Catalog(block) => validate_catalog_statement_block(block, scope),
        Statement::Let(_) => {
            validate_statement(statement, scope)?;
            Ok(QueryOutput::empty())
        }
    }
}

pub(super) fn validate_graph_expression(expression: &GraphExpression, scope: &SemanticContext) -> Result<(), GqlError> {
    validate_graph_value(expression, scope, false)
}

pub(super) fn validate_graph_value(
    graph: &GraphExpression,
    scope: &SemanticContext,
    require_binding: bool,
) -> Result<(), GqlError> {
    match &graph.value {
        GraphExpressionValue::Object(object) => scope.validate(object.expression()),
        GraphExpressionValue::Catalog(reference) => validate_object_reference(reference),
        GraphExpressionValue::DelimitedName(name) | GraphExpressionValue::Parameter(name) => {
            validate_object_name(name, &graph.span)
        }
        GraphExpressionValue::NameOrVariable(name) => {
            validate_object_name_or_binding(name, &graph.span, scope, require_binding)
        }
        GraphExpressionValue::Home { .. } | GraphExpressionValue::Current { .. } => Ok(()),
    }
}

pub(super) fn validate_binding_table_expression(
    table: &BindingTableExpression,
    scope: &SemanticContext,
    require_binding: bool,
) -> Result<(), GqlError> {
    validate_binding_table_output(table, scope, require_binding).map(|_| ())
}

pub(super) fn validate_binding_table_output(
    table: &BindingTableExpression,
    scope: &SemanticContext,
    require_binding: bool,
) -> Result<Option<QueryOutput>, GqlError> {
    match &table.value {
        BindingTableExpressionValue::Object(object) => scope.validate(object.expression()),
        BindingTableExpressionValue::Query(query) => {
            require_read_only_query(query, &table.span)?;
            return validate_query_output(query, &mut scope.clone()).map(Some);
        }
        BindingTableExpressionValue::Catalog(reference) => validate_object_reference(reference),
        BindingTableExpressionValue::DelimitedName(name) | BindingTableExpressionValue::Parameter(name) => {
            validate_object_name(name, &table.span)
        }
        BindingTableExpressionValue::NameOrVariable(name) => {
            validate_object_name_or_binding(name, &table.span, scope, require_binding)
        }
    }?;
    Ok(None)
}

pub(super) fn validate_object_reference(reference: &CatalogObjectReference) -> Result<(), GqlError> {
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
    scope: &SemanticContext,
    require_binding: bool,
) -> Result<(), GqlError> {
    validate_object_name(name, span)?;
    if require_binding && scope.get(name).is_none() {
        return Err(validation_err(format!("Unknown variable '{name}'"), Some(span)));
    }
    Ok(())
}
