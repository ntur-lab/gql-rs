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

/// Function to validate a query, ensuring that all components of the query are structurally and semantically correct according to the rules of the query language. This function recursively validates each part of the query, including MATCH clauses, LET statements, FILTER conditions, HAVING conditions, FOR clauses, pagination clauses, CALL clauses, and subqueries. It also manages the scope of declared variables to ensure that all references are valid and that there are no naming conflicts.
pub(super) fn validate_query_clauses(basic: &QueryClauses, scope: &mut SemanticContext) -> Result<QueryOutput, GqlError> {
    for step in &basic.pipeline {
        match step {
            QueryClause::Insert(insert) => validate_insert_statement(insert, scope)?,
            QueryClause::Set(set) => validate_set_items(&set.items, scope)?,
            QueryClause::Remove(remove) => validate_remove_items(&remove.remove_clause, scope)?,
            QueryClause::Delete(delete) => {
                for expression in &delete.delete_clause.expressions {
                    scope.validate(expression)?;
                }
            }
            QueryClause::Match(match_clause) => {
                validate_match_clause(match_clause, scope)?;
            }
            QueryClause::Let(let_stmt) => {
                validate_let_statement(let_stmt, scope)?;
            }
            QueryClause::Filter(filter_clause) => {
                validate_condition(&filter_clause.condition, scope, "WHERE/FILTER", &filter_clause.span)?;
                check_no_aggregates_in_where(&filter_clause.condition)?;
            }
            QueryClause::Having(having_clause) => {
                validate_condition(&having_clause.condition, scope, "HAVING", &having_clause.span)?;
            }
            QueryClause::For(for_clause) => {
                let var_name = for_clause.variable.trim();
                if var_name.is_empty() {
                    return Err(validation_err(
                        "FOR variable name cannot be empty".to_string(),
                        Some(&for_clause.span.clone()),
                    ));
                }
                scope.validate(&for_clause.expression)?;
                let item = match scope.infer(&for_clause.expression) {
                    Some(TypeSpec::List { element_type, .. }) => Symbol::declared(&element_type, &for_clause.span),
                    _ => Symbol::new(None, None, &for_clause.span),
                };
                scope.bind(var_name, item);

                if let Some(ordinality_or_offset_var) = &for_clause.ordinality_or_offset_variable {
                    let ord_var = ordinality_or_offset_var.trim();
                    if ord_var.is_empty() {
                        return Err(validation_err(
                            "FOR ordinality/offset variable name cannot be empty".to_string(),
                            Some(&for_clause.span.clone()),
                        ));
                    }
                    if ord_var == var_name {
                        return Err(validation_err(
                            "FOR ordinality/offset duplicates its iteration variable",
                            Some(&for_clause.span),
                        ));
                    }
                    scope.bind(
                        ord_var,
                        Symbol::new(Some(TypeSpec::integer()), Some(false), &for_clause.span),
                    );
                }
            }
            QueryClause::Page(page_stmt) => {
                if let Some(order_clause) = &page_stmt.order_clause {
                    validate_typed_order_clause(order_clause, scope)?;
                }
                if let Some(limit_clause) = &page_stmt.limit_clause {
                    validate_limit_clause(limit_clause)?;
                }
            }
            QueryClause::Call(call_clause) | QueryClause::DataModifyingCall(call_clause) => {
                validate_call_clause(call_clause, scope)?;
            }
            QueryClause::UseGraph(graph_expr) => {
                validate_graph_expression(graph_expr, scope)?;
            }
            QueryClause::FromSubquery(from_query) => {
                require_read_only_query(from_query, &basic.span)?;
                let mut nested_scope = scope.clone();
                let output = validate_query_output(from_query, &mut nested_scope)?;
                scope.import(&output.bindings);
            }
        }
    }

    match &basic.result_statement {
        None | Some(PrimitiveResultStatement::Finish { .. }) => {}
        Some(PrimitiveResultStatement::Return {
            return_clause,
            group_clause,
            page_clause,
            span: _,
        }) => {
            let mut return_aliases = HashSet::new();

            validate_typed_return_clause_with_aliases(return_clause, scope, &mut return_aliases)?;

            if let Some(group) = group_clause {
                validate_group_clause(group, scope.names(), &return_aliases)?;
                validate_non_aggregated_return_variables_in_group_by(return_clause, group)?;
                if matches!(return_clause.projection, ReturnProjection::Wildcard) {
                    let grouped: HashSet<&str> = group
                        .keys
                        .as_ref()
                        .into_iter()
                        .flatten()
                        .map(|key| match key {
                            GroupKey::BindingVariable { name, .. } => name.trim(),
                        })
                        .collect();
                    let mut variables: Vec<&String> = scope.names().iter().collect();
                    variables.sort();
                    for variable in variables {
                        if !grouped.contains(variable.as_str()) {
                            return Err(validation_err(
                                format!(
                                    "Non-aggregated variable '{}' in RETURN * must appear in GROUP BY",
                                    variable
                                ),
                                Some(&return_clause.span),
                            ));
                        }
                    }
                }
            }

            if let Some(page) = page_clause {
                if let Some(order_clause) = &page.order_clause {
                    let mut order_scope = scope.clone();
                    order_scope.import(&project_return(return_clause, scope).bindings);
                    validate_typed_order_clause(order_clause, &order_scope)?;
                }
                if let Some(limit_clause) = &page.limit_clause {
                    validate_limit_clause(limit_clause)?;
                }
            }
        }
    }

    Ok(match &basic.result_statement {
        Some(PrimitiveResultStatement::Return { return_clause, .. }) => project_return(return_clause, scope),
        Some(PrimitiveResultStatement::Finish { .. }) => QueryOutput::finished(),
        None => QueryOutput::empty(),
    })
}

fn project_return(return_clause: &ReturnClause, scope: &SemanticContext) -> QueryOutput {
    let ReturnProjection::Items(items) = &return_clause.projection else {
        return QueryOutput::projected(
            scope
                .iter()
                .map(|(name, symbol)| OutputColumn {
                    names: vec![name.to_owned()],
                    symbol: symbol.clone(),
                    explicit_alias: false,
                })
                .collect(),
        );
    };

    QueryOutput::projected(
        items
            .iter()
            .map(|item| {
                let symbol = scope.expression_symbol(&item.expression, &item.span);
                let names = match &item.alias {
                    Some(alias) => vec![alias.trim().to_owned()],
                    None => derive_output_names_from_expression(&item.expression),
                };
                OutputColumn {
                    names,
                    symbol,
                    explicit_alias: item.alias.is_some(),
                }
            })
            .collect(),
    )
}

/// Function to validate a MATCH clause, ensuring that all patterns and their components are structurally and semantically correct. This includes checking that path patterns are well-formed, that any variables used are properly declared and do not conflict with each other, and that any mode-specific constraints on patterns are respected. The function also manages the scope of declared variables to ensure that they are available for subsequent query steps.
/// Helper function to extract projected names from a terminal RETURN result statement.
#[cfg(test)]
pub(super) fn collect_projected_output_names_from_result(result: &PrimitiveResultStatement) -> HashSet<String> {
    let mut names = HashSet::new();

    let PrimitiveResultStatement::Return { return_clause, .. } = result else {
        return names;
    };

    let ReturnProjection::Items(items) = &return_clause.projection else {
        return names;
    };

    for item in items {
        if let Some(alias) = &item.alias {
            let trimmed = alias.trim();
            if !trimmed.is_empty() {
                names.insert(trimmed.to_string());
                continue;
            }
        }

        names.extend(derive_output_names_from_expression(&item.expression));
    }

    names
}

/// Helper function to derive a stable output name from a projection expression when possible.
pub(super) fn derive_output_names_from_expression(expression: &Expression) -> Vec<String> {
    if let Some(name) = expression.object_name_or_variable() {
        return vec![name.to_owned()];
    }
    if let Some(operand) = expression.object_operand() {
        return derive_output_names_from_expression(operand);
    }
    match expression {
        Expression::Variable { name, span: _ } => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_string()]
            }
        }
        Expression::PropertyAccess(prop) => {
            let trimmed = prop.property.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                let mut out = Vec::new();
                let object = prop.object.trim();
                let property = prop.property.trim();
                if !property.is_empty() {
                    out.push(property.to_string());
                }
                if !object.is_empty() && !property.is_empty() {
                    out.push(format!("{}.{}", object, property));
                }
                out
            }
        }
        _ => Vec::new(),
    }
}

/// Function to validate LET definitions and updates variable scope incrementally.
pub(super) fn validate_let_statement(let_statement: &LetStatement, scope: &mut SemanticContext) -> Result<(), GqlError> {
    if let_statement.variable_definitions.is_empty() {
        return Err(validation_err(
            "LET statement must contain at least one variable definition".to_string(),
            Some(&let_statement.span.clone()),
        ));
    }

    let mut local_names = HashSet::new();

    for def in &let_statement.variable_definitions {
        let name = def.variable_name.trim();

        if name.is_empty() {
            return Err(validation_err(
                "LET variable name cannot be empty".to_string(),
                Some(&let_statement.span.clone()),
            ));
        }

        if !local_names.insert(name.to_string()) {
            return Err(validation_err(
                format!("Duplicate LET variable in same clause: {}", name),
                Some(&let_statement.span.clone()),
            ));
        }

        validate_let_definition(def, scope)?;
    }

    Ok(())
}

pub(super) fn validate_let_definition(
    definition: &VariableDefinition,
    scope: &mut SemanticContext,
) -> Result<(), GqlError> {
    scope.validate(&definition.expression)?;
    validate_declared_variable_type(definition, scope.names(), scope.types())?;
    let symbol = match &definition.declared_type {
        Some(data_type) => Symbol::declared(data_type, &definition.span),
        None => scope.expression_symbol(&definition.expression, &definition.span),
    };
    scope.bind(definition.variable_name.trim(), symbol);
    Ok(())
}

/// Function to validate RETURN items and enforce alias uniqueness rules.
fn validate_typed_return_clause_with_aliases(
    return_clause: &ReturnClause,
    scope: &SemanticContext,
    return_aliases: &mut HashSet<String>,
) -> Result<(), GqlError> {
    let ReturnProjection::Items(items) = &return_clause.projection else {
        return Ok(());
    };

    if items.is_empty() {
        return Err(validation_err(
            "RETURN clause must contain at least one item".to_string(),
            Some(&return_clause.span.clone()),
        ));
    }

    for item in items {
        scope.validate(&item.expression)?;

        if let Some(alias) = &item.alias {
            let trimmed = alias.trim();
            if trimmed.is_empty() {
                return Err(validation_err(
                    "RETURN alias cannot be empty".to_string(),
                    Some(&return_clause.span.clone()),
                ));
            } else if !return_aliases.insert(trimmed.to_string()) {
                return Err(validation_err(
                    format!("Duplicate RETURN alias: {}", trimmed),
                    Some(&return_clause.span.clone()),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn validate_return_clause_with_aliases(
    clause: &ReturnClause,
    names: &HashSet<String>,
    aliases: &mut HashSet<String>,
) -> Result<(), GqlError> {
    let scope = SemanticContext::from_expression_scope(names, &HashMap::new());
    validate_typed_return_clause_with_aliases(clause, &scope, aliases)
}

/// Function to validate GROUP BY clause shape and referenced grouping keys.
pub(super) fn validate_group_clause(
    group_clause: &GroupClause,
    declared_variables: &HashSet<String>,
    return_aliases: &HashSet<String>,
) -> Result<(), GqlError> {
    if group_clause.is_empty_grouping_set {
        if let Some(keys) = &group_clause.keys
            && !keys.is_empty()
        {
            return Err(validation_err(
                "GROUP BY () cannot contain grouping keys".to_string(),
                Some(&group_clause.span.clone()),
            ));
        }
        return Ok(());
    }

    let Some(keys) = &group_clause.keys else {
        return Err(validation_err(
            "GROUP BY must contain at least one key or be GROUP BY ()".to_string(),
            Some(&group_clause.span.clone()),
        ));
    };

    if keys.is_empty() {
        return Err(validation_err(
            "GROUP BY keys cannot be empty unless GROUP BY () is used".to_string(),
            Some(&group_clause.span.clone()),
        ));
    }

    for key in keys {
        match key {
            GroupKey::BindingVariable { name, span } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(validation_err("GROUP BY key cannot be empty", Some(span)));
                } else if !declared_variables.contains(trimmed) && !return_aliases.contains(trimmed) {
                    return Err(validation_err(
                        format!("Unknown variable '{}' in GROUP BY", trimmed),
                        Some(span),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Function to ensure non-aggregated RETURN variables are covered by GROUP BY.
pub(super) fn validate_non_aggregated_return_variables_in_group_by(
    return_clause: &ReturnClause,
    group_clause: &GroupClause,
) -> Result<(), GqlError> {
    let grouped_keys: HashSet<&str> = group_clause
        .keys
        .as_ref()
        .map(|keys| {
            keys.iter()
                .map(|key| match key {
                    GroupKey::BindingVariable { name, span: _ } => name.trim(),
                })
                .filter(|name| !name.is_empty())
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default();

    let ReturnProjection::Items(items) = &return_clause.projection else {
        return Ok(());
    };

    for item in items {
        let mut non_aggregated_refs = HashSet::new();
        collect_non_aggregated_variable_refs(&item.expression, false, &mut non_aggregated_refs);

        if non_aggregated_refs.is_empty() {
            continue;
        }

        let alias_is_grouped = item
            .alias
            .as_ref()
            .map(|alias| grouped_keys.contains(alias.trim()))
            .unwrap_or(false);

        if alias_is_grouped {
            continue;
        }

        for var in non_aggregated_refs {
            if !grouped_keys.contains(var.as_str()) {
                return Err(validation_err(
                    format!("Non-aggregated variable '{}' in RETURN must appear in GROUP BY", var),
                    Some(&return_clause.span.clone()),
                ));
            }
        }
    }

    Ok(())
}

/// Helper function to collect variable references that are outside aggregate function boundaries.
pub(super) fn collect_non_aggregated_variable_refs(
    expression: &Expression,
    inside_function: bool,
    refs: &mut HashSet<String>,
) {
    match expression {
        Expression::Binary(binary) => {
            collect_non_aggregated_variable_refs(&binary.left, inside_function, refs);
            collect_non_aggregated_variable_refs(&binary.right, inside_function, refs);
        }
        Expression::Unary(unary) => {
            collect_non_aggregated_variable_refs(&unary.expression, inside_function, refs);
        }
        Expression::Variable { name, span: _ } => {
            if !inside_function {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    refs.insert(trimmed.to_string());
                }
            }
        }
        Expression::PropertyAccess(property_access) => {
            if !inside_function {
                let obj = property_access.object.trim();
                if !obj.is_empty() {
                    refs.insert(obj.to_string());
                }
            }
        }
        Expression::FunctionCall(_) => {}
        Expression::IsPredicate(predicate) => {
            collect_non_aggregated_variable_refs(&predicate.expression, inside_function, refs);
        }
        Expression::Array(array) => {
            for item in &array.elements {
                collect_non_aggregated_variable_refs(item, inside_function, refs);
            }
        }
        Expression::Case(case_expression) => {
            collect_non_aggregated_variable_refs_in_case(case_expression, inside_function, refs);
        }
        Expression::Cast(cast_expression) => {
            collect_non_aggregated_variable_refs(&cast_expression.expression, inside_function, refs);
        }
        Expression::InlineLet(inline_let) => {
            for def in &inline_let.variable_definitions {
                collect_non_aggregated_variable_refs(&def.expression, inside_function, refs);
            }
            collect_non_aggregated_variable_refs(&inline_let.evaluation_expression, inside_function, refs);
        }
        Expression::Subquery(_) => {}
        Expression::Graph(_) | Expression::BindingTable(_) => {
            if let Some(operand) = expression.object_operand() {
                collect_non_aggregated_variable_refs(operand, inside_function, refs);
            } else if !inside_function && let Some(name) = expression.object_name_or_variable() {
                refs.insert(name.to_owned());
            }
        }
        Expression::Literal(_) => {}
        Expression::PathConstructor(elements) => {
            for expr in elements {
                collect_non_aggregated_variable_refs(expr, inside_function, refs);
            }
        }
        Expression::WhenOperand(operand) => {
            if let WhenOperandKind::Comparison { right, .. } = &operand.kind {
                collect_non_aggregated_variable_refs(right, inside_function, refs);
            }
        }
        Expression::Map(property_items) => {
            for property in property_items {
                collect_non_aggregated_variable_refs(&property.value, inside_function, refs);
            }
        }
    }
}

/// Function to validate ORDER BY items against declared variables and return aliases.
pub(super) fn validate_typed_order_clause(order_clause: &OrderClause, scope: &SemanticContext) -> Result<(), GqlError> {
    if order_clause.items.is_empty() {
        return Err(validation_err(
            "ORDER BY must contain at least one sort item".to_string(),
            Some(&order_clause.span.clone()),
        ));
    }

    for item in &order_clause.items {
        scope.validate(&item.expression)?;
        if let Some(order_type) = scope.infer(&item.expression) {
            let sortable = is_numeric_type(&order_type)
                || is_string_like_type(&order_type)
                || is_temporal_like_type(&order_type)
                || is_boolean_type(&order_type)
                || matches!(order_type, TypeSpec::Any)
                || (matches!(&item.expression, Expression::Variable { .. })
                    && matches!(
                        order_type,
                        TypeSpec::Node { .. } | TypeSpec::Edge { .. } | TypeSpec::Path
                    ));
            if !sortable {
                return Err(validation_err(
                    format!("ORDER BY expression has non-sortable type {}", type_name(&order_type)),
                    Some(&item.span.clone()),
                ));
            }
        }
    }
    Ok(())
}

/// Function to validate LIMIT/OFFSET presence and internal page values.

#[cfg(test)]
pub(super) fn validate_order_clause(
    clause: &OrderClause,
    names: &HashSet<String>,
    aliases: Option<&HashSet<String>>,
) -> Result<(), GqlError> {
    let mut scope = SemanticContext::from_expression_scope(names, &HashMap::new());
    for name in aliases.into_iter().flatten() {
        scope.bind(name, Symbol::new(None, None, &clause.span));
    }
    validate_typed_order_clause(clause, &scope)
}
pub(super) fn validate_limit_clause(limit_clause: &LimitClause) -> Result<(), GqlError> {
    if limit_clause.count.is_none() && limit_clause.offset.is_none() {
        return Err(validation_err(
            "LIMIT/OFFSET clause cannot be empty".to_string(),
            Some(&limit_clause.span.clone()),
        ));
    }

    if let Some(count) = &limit_clause.count {
        validate_page_value("LIMIT", count)?;
    }

    if let Some(offset) = &limit_clause.offset {
        validate_page_value("OFFSET/SKIP", offset)?;
    }
    Ok(())
}

/// Function to validate a page value used in LIMIT/OFFSET clauses.
pub(super) fn validate_page_value(name: &str, value: &PageValue) -> Result<(), GqlError> {
    match value {
        PageValue::Number { value: _, span: _ } => {}
        PageValue::Parameter { name: param, span } => {
            let p = param.trim();
            if p.is_empty() {
                return Err(validation_err(
                    format!("{} parameter cannot be empty", name),
                    Some(span),
                ));
            } else if !p.starts_with('$') {
                return Err(validation_err(
                    format!("{} parameter must start with '$'", name),
                    Some(span),
                ));
            }
        }
    }
    Ok(())
}

/// Returns the type to compare with the test expression of a simple CASE.
///
/// A plain WHEN value is compared as it is. A partial comparison (`WHEN < 5`)
/// is completed with the test expression as its left operand, so its right
/// operand is the value to compare. Partial predicates such as `WHEN IS NULL`
/// or `WHEN IS TYPED INT` apply to a test value of any type: there is nothing
/// to compare.
fn simple_case_when_value_type(
    when_value: &Expression,
    inferred: &HashMap<String, TypeSpec>,
    declared_variables: &HashSet<String>,
) -> Option<TypeSpec> {
    match when_value {
        Expression::WhenOperand(operand) => match &operand.kind {
            WhenOperandKind::Comparison { right, .. } => infer_expression_type(right, inferred, Some(declared_variables)),
            _ => None,
        },
        other => infer_expression_type(other, inferred, Some(declared_variables)),
    }
}

/// Function to validate CASE branches and optional ELSE expressions.
pub(super) fn validate_typed_case_expression(
    case_expression: &CaseExpression,
    scope: &SemanticContext,
) -> Result<(), GqlError> {
    match &case_expression.case_type {
        CaseType::Simple(simple_case) => {
            scope.validate(&simple_case.test_expression)?;
            let test_type = scope.infer(&simple_case.test_expression);

            for branch in &simple_case.when_branches {
                for when_value in &branch.when_values {
                    scope.validate(when_value)?;
                    if let (Some(t), Some(w)) = (
                        test_type.clone(),
                        simple_case_when_value_type(when_value, scope.types(), scope.names()),
                    ) && !are_comparison_types_compatible(&t, &w)
                    {
                        return Err(validation_err(
                            format!(
                                "CASE simple WHEN value type {} is incompatible with test expression type {}",
                                type_name(&w),
                                type_name(&t)
                            ),
                            Some(&branch.span.clone()),
                        ));
                    }
                }
                scope.validate(&branch.then_expression)?;
            }

            if let Some(else_expr) = &simple_case.else_expression {
                scope.validate(else_expr)?;
            }
        }
        CaseType::Searched(searched_case) => {
            for branch in &searched_case.when_branches {
                validate_condition(&branch.condition, scope, "CASE searched WHEN", &branch.span)?;
                scope.validate(&branch.then_expression)?;
            }

            if let Some(else_expr) = &searched_case.else_expression {
                scope.validate(else_expr)?;
            }
        }
    }

    Ok(())
}

/// Function to validate that a predicate condition expression evaluates to a BOOLEAN type or compatible type, and to provide context-specific error messages if the condition is invalid. This function is used to ensure that conditions in WHERE/FILTER and HAVING clauses are semantically correct and will not lead to runtime errors due to type incompatibilities.
fn validate_predicate_type(
    expression: &Expression,
    declared_variables: &HashSet<String>,
    inferred: &HashMap<String, TypeSpec>,
    context_name: &str,
    span: Option<&Span>,
) -> Result<(), GqlError> {
    let Some(cond_type) = infer_expression_type(expression, inferred, Some(declared_variables)) else {
        return Ok(());
    };

    if !is_boolean_type(&cond_type) && !matches!(cond_type, TypeSpec::Any | TypeSpec::BindingTable { .. }) {
        return Err(validation_err(
            format!(
                "{} requires a BOOLEAN condition, got {}",
                context_name,
                type_name(&cond_type)
            ),
            span,
        ));
    }

    Ok(())
}

pub(super) fn validate_condition(
    expression: &Expression,
    scope: &SemanticContext,
    name: &str,
    span: &Span,
) -> Result<(), GqlError> {
    scope.validate(expression)?;
    validate_predicate_type(expression, scope.names(), scope.types(), name, Some(span))
}

#[cfg(test)]
pub(super) fn validate_case_expression(expression: &CaseExpression, names: &HashSet<String>) -> Result<(), GqlError> {
    validate_typed_case_expression(
        expression,
        &SemanticContext::from_expression_scope(names, &HashMap::new()),
    )
}

#[cfg(test)]
pub(super) fn validate_predicate_condition_type(
    expression: &Expression,
    names: &HashSet<String>,
    context: &str,
) -> Result<(), GqlError> {
    validate_predicate_type(expression, names, &HashMap::new(), context, None)
}

/// Helper function to collect non-aggregated variable references from CASE expression trees.
pub(super) fn collect_non_aggregated_variable_refs_in_case(
    case_expression: &CaseExpression,
    inside_function: bool,
    refs: &mut HashSet<String>,
) {
    match &case_expression.case_type {
        CaseType::Simple(simple_case) => {
            collect_non_aggregated_variable_refs(&simple_case.test_expression, inside_function, refs);

            for branch in &simple_case.when_branches {
                for when_value in &branch.when_values {
                    collect_non_aggregated_variable_refs(when_value, inside_function, refs);
                }
                collect_non_aggregated_variable_refs(&branch.then_expression, inside_function, refs);
            }

            if let Some(else_expr) = &simple_case.else_expression {
                collect_non_aggregated_variable_refs(else_expr, inside_function, refs);
            }
        }
        CaseType::Searched(searched_case) => {
            for branch in &searched_case.when_branches {
                collect_non_aggregated_variable_refs(&branch.condition, inside_function, refs);
                collect_non_aggregated_variable_refs(&branch.then_expression, inside_function, refs);
            }

            if let Some(else_expr) = &searched_case.else_expression {
                collect_non_aggregated_variable_refs(else_expr, inside_function, refs);
            }
        }
    }
}
