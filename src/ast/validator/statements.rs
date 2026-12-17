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

/// Function to validate a Query AST node, ensuring that all components of the query are semantically correct according to the GQL specification. This includes validating the structure of the query, checking for correct usage of variables, ensuring that clauses are consistent with each other, and enforcing any specific rules related to the types of queries (e.g., basic vs set operation). The function takes a mutable reference to a set of declared variables to track variable usage across the query and its subqueries.
pub(super) fn validate_query(query: &Query, declared_variables: &mut SemanticContext) -> Result<(), GqlError> {
    validate_query_output(query, declared_variables).map(|_| ())
}

pub(super) fn require_read_only_query(query: &Query, span: &Span) -> Result<(), GqlError> {
    if query.transaction_intent().has_known_write() {
        return Err(validation_err(
            "This query context requires a read-only query",
            Some(span),
        ));
    }
    Ok(())
}

/// Validates a query and returns only the bindings exposed by its result.
pub(super) fn validate_query_output(
    query: &Query,
    declared_variables: &mut SemanticContext,
) -> Result<QueryOutput, GqlError> {
    match query {
        Query::Basic(basic) => validate_query_clauses(basic, declared_variables),
        Query::Nested(nested) => {
            require_read_only_query(query, &nested.span)?;
            if !nested
                .body
                .statements
                .iter()
                .all(Statement::is_query_without_known_writes)
            {
                return Err(validation_err(
                    "Nested query must contain query statements",
                    Some(&nested.span),
                ));
            }
            if let Some(graph) = &nested.graph_expression {
                validate_graph_expression(graph, declared_variables)?;
            }
            validate_procedure_body(&nested.body, declared_variables)
        }
        Query::SetOperation(set_op) => validate_set_operation_query(set_op, declared_variables),
    }
}

/// Function to validate a Statement AST node, ensuring that all components of the statement are semantically correct according to the GQL specification.
pub(super) fn validate_statement(statement: &Statement, declared_variables: &mut SemanticContext) -> Result<(), GqlError> {
    match statement {
        Statement::Query(query) => validate_query(query, declared_variables),
        Statement::Focused(focused) => {
            validate_graph_expression(&focused.graph_expression, declared_variables)?;
            validate_statement(&focused.statement, declared_variables)
        }
        Statement::Nested(body) => validate_procedure_body(body, declared_variables).map(|_| ()),
        Statement::Let(let_stmt) => validate_let_statement(let_stmt, declared_variables),
        Statement::Catalog(catalog_block) => {
            validate_catalog_statement_block(catalog_block, declared_variables).map(|_| ())
        }
    }
}

/// Function to validate Catalog statements, ensuring that each statement in the block is semantically correct according to the GQL specification. This includes validating schema and graph names, checking for consistency in CREATE GRAPH clauses, and ensuring that raw Catalog statements are not empty.
pub(super) fn validate_catalog_statement_block(
    block: &CatalogStatementBlock,
    declared_variables: &mut SemanticContext,
) -> Result<QueryOutput, GqlError> {
    if block.statements.is_empty() {
        return Err(validation_err("Catalog block cannot be empty".to_string(), None));
    }

    let mut output = QueryOutput::empty();
    for statement in &block.statements {
        output = validate_catalog_statement(statement, declared_variables)?;
    }

    Ok(output)
}

/// Function to validate a Catalog statement, ensuring that the specific type of Catalog statement is semantically correct according to the GQL specification. This includes validating schema and graph names, checking for consistency in CREATE GRAPH clauses, and ensuring that raw Catalog statements are not empty. Each type of Catalog statement has its own set of validation rules that are enforced by this function.
pub(super) fn validate_catalog_statement(
    statement: &CatalogStatement,
    declared_variables: &mut SemanticContext,
) -> Result<QueryOutput, GqlError> {
    match statement {
        CatalogStatement::CreateSchema(stmt) => {
            validate_catalog_schema_name(&stmt.target)?;
        }
        CatalogStatement::DropSchema(stmt) => {
            validate_catalog_schema_name(&stmt.target)?;
        }
        CatalogStatement::CreateGraph(stmt) => {
            if stmt.or_replace && stmt.if_not_exists {
                return Err(validation_err(
                    "CREATE GRAPH cannot contain both OR REPLACE and IF NOT EXISTS".to_string(),
                    Some(&stmt.target.span.clone()),
                ));
            }

            validate_catalog_object_name(&stmt.target)?;
            validate_create_graph_type_clause(&stmt.graph_type_clause, declared_variables)?;
            if let Some(source) = &stmt.graph_source {
                validate_graph_expression(&source.graph_expression, declared_variables)?;
            }
        }
        CatalogStatement::DropGraph(stmt) => {
            validate_catalog_object_name(&stmt.target)?;
        }
        CatalogStatement::CreateGraphType(stmt) => {
            if stmt.or_replace && stmt.if_not_exists {
                return Err(validation_err(
                    "CREATE GRAPH TYPE cannot contain both OR REPLACE and IF NOT EXISTS".to_string(),
                    Some(&stmt.target.span.clone()),
                ));
            }

            validate_catalog_object_name(&stmt.target)?;
            validate_graph_type_source_clause(&stmt.source, declared_variables)?;
        }
        CatalogStatement::DropGraphType(stmt) => {
            validate_catalog_object_name(&stmt.target)?;
        }
        CatalogStatement::Call(stmt) => {
            return validate_call_clause(&stmt.call_clause, declared_variables);
        }
    }

    Ok(QueryOutput::empty())
}

/// Function to validate a CALL clause within a Catalog statement, ensuring that the procedure name is not empty and that any provided arguments are semantically correct according to the GQL specification. This includes checking that argument expressions are valid and that any variables used in the arguments are properly declared.
pub(super) fn validate_catalog_schema_name(name: &CatalogSchemaName) -> Result<(), GqlError> {
    if name.absolute_directory_path.trim().is_empty() {
        return Err(validation_err(
            "Catalog schema absolute directory path cannot be empty".to_string(),
            Some(&name.span.clone()),
        ));
    }

    if name.schema_name.trim().is_empty() {
        return Err(validation_err(
            "Catalog schema name cannot be empty".to_string(),
            Some(&name.span.clone()),
        ));
    }

    Ok(())
}

/// Function to validate a CALL clause within a Catalog statement, ensuring that the procedure name is not empty and that any provided arguments are semantically correct according to the GQL specification. This includes checking that argument expressions are valid and that any variables used in the arguments are properly declared.
pub(super) fn validate_catalog_object_name(name: &CatalogObjectName) -> Result<(), GqlError> {
    if name.name.trim().is_empty() {
        return Err(validation_err(
            "Catalog object name cannot be empty".to_string(),
            Some(&name.span.clone()),
        ));
    }

    if let Some(parent) = &name.parent
        && parent.trim().is_empty()
    {
        return Err(validation_err(
            "Catalog object parent cannot be empty".to_string(),
            Some(&name.span.clone()),
        ));
    }

    Ok(())
}

/// Function to validate a CALL clause within a Catalog statement, ensuring that the procedure name is not empty and that any provided arguments are semantically correct according to the GQL specification. This includes checking that argument expressions are valid and that any variables used in the arguments are properly declared.
pub(super) fn validate_create_graph_type_clause(
    clause: &CreateGraphTypeClause,
    scope: &SemanticContext,
) -> Result<(), GqlError> {
    match clause {
        CreateGraphTypeClause::Open(_) => Ok(()),
        CreateGraphTypeClause::Of(of_clause) => match of_clause {
            OfGraphTypeClause::LikeGraph { graph_expression } => validate_graph_expression(graph_expression, scope),
            OfGraphTypeClause::TypedReference {
                graph_type_reference, ..
            } => {
                if graph_type_reference.trim().is_empty() {
                    return Err(validation_err(
                        "OF GRAPH TYPE reference cannot be empty".to_string(),
                        None,
                    ));
                }
                Ok(())
            }
            OfGraphTypeClause::TypedNestedSpecification {
                nested_graph_type_specification,
                ..
            } => validate_nested_graph_type_specification(nested_graph_type_specification),
        },
    }
}

/// Function to validate a CALL clause within a Catalog statement, ensuring that the procedure name is not empty and that any provided arguments are semantically correct according to the GQL specification. This includes checking that argument expressions are valid and that any variables used in the arguments are properly declared.
pub(super) fn validate_graph_type_source_clause(
    clause: &GraphTypeSourceClause,
    scope: &SemanticContext,
) -> Result<(), GqlError> {
    match clause {
        GraphTypeSourceClause::CopyOf {
            graph_type_reference, ..
        } => {
            if graph_type_reference.trim().is_empty() {
                return Err(validation_err(
                    "COPY OF graph type reference cannot be empty".to_string(),
                    None,
                ));
            }
            Ok(())
        }
        GraphTypeSourceClause::LikeGraph { graph_expression } => validate_graph_expression(graph_expression, scope),
        GraphTypeSourceClause::NestedSpecification {
            nested_graph_type_specification,
            ..
        } => validate_nested_graph_type_specification(nested_graph_type_specification),
    }
}

/// Validates session commands in a scope separate from procedure-local bindings.
pub(super) fn validate_session_set_clause(clause: &SessionSetClause) -> Result<(), GqlError> {
    let scope = SemanticContext::default();
    match clause {
        SessionSetClause::Schema {
            schema_reference,
            schema_span,
        } => validate_session_schema(schema_reference, schema_span),
        SessionSetClause::Graph { graph_expression, .. } => validate_graph_expression(graph_expression, &scope),
        SessionSetClause::TimeZone { value, value_span } => {
            if value.trim().is_empty() {
                return Err(validation_err(
                    "SESSION SET TIME ZONE value cannot be empty",
                    Some(value_span),
                ));
            }
            Ok(())
        }
        SessionSetClause::Parameter(parameter) => validate_session_parameter(parameter, &scope),
    }
}

fn validate_session_schema(reference: &SchemaReference, span: &Span) -> Result<(), GqlError> {
    let path = match reference {
        SchemaReference::Absolute { path } => path,
        SchemaReference::Relative { parent_levels, path } if *parent_levels > 0 => path,
        SchemaReference::Relative { .. } => {
            return Err(validation_err(
                "Relative session schema must identify a parent",
                Some(span),
            ));
        }
        SchemaReference::Parameter(name) => {
            if !name.strip_prefix("$$").is_some_and(|name| !name.trim().is_empty()) {
                return Err(validation_err(
                    "Invalid substituted session schema reference",
                    Some(span),
                ));
            }
            return Ok(());
        }
        SchemaReference::Current | SchemaReference::Home | SchemaReference::CurrentDirectory => return Ok(()),
    };
    if path.iter().any(|name| name.trim().is_empty()) {
        return Err(validation_err(
            "Session schema path component cannot be empty",
            Some(span),
        ));
    }
    Ok(())
}

fn validate_session_parameter(parameter: &SessionSetParameterClause, scope: &SemanticContext) -> Result<(), GqlError> {
    let name = &parameter.parameter_name.parameter;
    validate_session_parameter_name(name)?;
    let subject = format!("SESSION parameter '${}'", name.name);
    let declared = parameter.declared_type.as_ref();
    match &parameter.initializer {
        SessionParameterInitializer::Value { expression, span } => {
            scope.validate(expression)?;
            if let Some(declared) = declared {
                validate_initializer_type(
                    &subject,
                    expression,
                    &declared.value_type,
                    span,
                    scope.names(),
                    scope.types(),
                )?;
            }
        }
        SessionParameterInitializer::Graph { expression, .. } => {
            validate_graph_expression(expression, scope)?;
            let fallback = ValueType::nullable(TypeSpec::Graph { graph_type_spec: None });
            let expected = declared.map_or(&fallback, |declared| &declared.value_type);
            if !matches!(&expected.base, TypeSpec::Graph { .. }) {
                return Err(validation_err(
                    "SESSION graph parameter requires a graph type",
                    declared.map(|ty| &ty.span),
                ));
            }
            if let GraphExpressionValue::Object(object) = &expression.value {
                validate_initializer_type(
                    &subject,
                    object.expression(),
                    expected,
                    &expression.span,
                    scope.names(),
                    scope.types(),
                )?;
            }
        }
        SessionParameterInitializer::BindingTable { expression, .. } => {
            let output = validate_binding_table_output(expression, scope, false)?;
            let fallback = ValueType::nullable(TypeSpec::binding_table());
            let expected = declared.map_or(&fallback, |declared| &declared.value_type);
            let TypeSpec::BindingTable { fields } = &expected.base else {
                return Err(validation_err(
                    "SESSION table parameter requires a table type",
                    declared.map(|ty| &ty.span),
                ));
            };
            if let BindingTableExpressionValue::Object(object) = &expression.value {
                validate_initializer_type(
                    &subject,
                    object.expression(),
                    expected,
                    &expression.span,
                    scope.names(),
                    scope.types(),
                )?;
            }
            if let Some(fields) = fields
                && let Some(columns) = output.and_then(|output| output.columns)
            {
                validate_session_table_columns(&subject, fields, &columns, &expression.span)?;
            }
        }
    }
    Ok(())
}

fn validate_session_table_columns(
    subject: &str,
    fields: &[FieldType],
    columns: &[OutputColumn],
    span: &Span,
) -> Result<(), GqlError> {
    if fields.len() != columns.len() {
        return Err(validation_err(
            format!(
                "{subject} declares {} table fields but its initializer projects {} columns",
                fields.len(),
                columns.len()
            ),
            Some(span),
        ));
    }
    for (index, (field, column)) in fields.iter().zip(columns).enumerate() {
        if let Some(actual) = &column.symbol.data_type
            && !is_assignable_type(actual, &field.value_type.base)
        {
            return Err(validation_err(
                format!(
                    "{subject} table column {} expects {}, got {}",
                    index + 1,
                    type_name(&field.value_type.base),
                    type_name(actual)
                ),
                Some(&column.symbol.span),
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_session_reset_clause(clause: &SessionResetClause) -> Result<(), GqlError> {
    if let SessionResetTarget::Parameter { parameter, .. } = &clause.target {
        validate_session_parameter_name(parameter)?;
    }
    Ok(())
}

fn validate_session_parameter_name(parameter: &SessionParameterReference) -> Result<(), GqlError> {
    if parameter.name.trim().is_empty() {
        return Err(validation_err(
            "Session parameter name cannot be empty",
            Some(&parameter.span),
        ));
    }
    Ok(())
}

/// Checks declarations before resolving edge endpoints against local node aliases.
pub(super) fn validate_nested_graph_type_specification(
    specification: &NestedGraphTypeSpecification,
) -> Result<(), GqlError> {
    if specification.element_type_specifications.is_empty() {
        return Err(validation_err(
            "Nested graph type specification cannot be empty",
            Some(&specification.span),
        ));
    }

    let mut node_names = HashSet::new();
    let mut node_keys = HashSet::new();
    let mut anonymous_nodes = Vec::new();
    let mut aliases = HashMap::new();
    for element in &specification.element_type_specifications {
        if let ElementTypeSpecification::Node(node) = element {
            if let Some(name) = node.type_name.as_deref() {
                register_catalog_name(&mut node_names, name, "node type", &node.span)?;
            }
            validate_element_filler(node.filler.as_ref())?;
            let key = catalog_key_labels(node.filler.as_ref(), node.type_name.as_deref());
            if !key.is_empty() && !node_keys.insert(key.clone()) {
                return Err(validation_err("Duplicate node type key label set", Some(&node.span)));
            }
            if key.is_empty() && node.local_alias.is_none() && node.type_name.is_none() {
                let properties = endpoint_properties(node.filler.as_ref());
                if anonymous_nodes.contains(&properties) {
                    return Err(validation_err("Duplicate anonymous node type", Some(&node.span)));
                }
                anonymous_nodes.push(properties);
            }
            if let Some(alias) = node.local_alias.as_deref() {
                if alias.trim().is_empty() {
                    return Err(validation_err(
                        "Local node type alias cannot be empty",
                        Some(&node.span),
                    ));
                }
                let identity = if key.is_empty() {
                    EndpointIdentity::Alias(alias)
                } else {
                    EndpointIdentity::Labels(key)
                };
                if aliases.insert(alias, identity).is_some() {
                    return Err(validation_err(
                        format!("Duplicate local node type alias '{alias}'"),
                        Some(&node.span),
                    ));
                }
            }
        }
    }

    let mut edge_names = HashSet::new();
    let mut edge_families: HashMap<_, Vec<EdgeEndpoints<'_>>> = HashMap::new();
    for element in &specification.element_type_specifications {
        let ElementTypeSpecification::Edge(edge) = element else {
            continue;
        };
        if let Some(name) = edge.type_name.as_deref() {
            register_catalog_name(&mut edge_names, name, "edge type", &edge.span)?;
        }
        let kind = edge.direction.kind();
        if edge.declared_kind.is_some_and(|declared| declared != kind) {
            return Err(validation_err(
                "Declared edge kind conflicts with endpoint direction",
                Some(&edge.span),
            ));
        }
        validate_element_filler(edge.filler.as_ref())?;
        let source = resolve_catalog_endpoint(&edge.source, &aliases)?;
        let destination = resolve_catalog_endpoint(&edge.destination, &aliases)?;
        let key = catalog_key_labels(edge.filler.as_ref(), edge.type_name.as_deref());
        let endpoints = edge_families.entry(key).or_default();
        let duplicate = endpoints.iter().any(|existing| {
            existing.kind == kind
                && ((existing.source == source && existing.destination == destination)
                    || (kind == EdgeTypeKind::Undirected
                        && existing.source == destination
                        && existing.destination == source))
        });
        if duplicate {
            return Err(validation_err(
                "Duplicate endpoints for an edge type key label set",
                Some(&edge.span),
            ));
        }
        endpoints.push(EdgeEndpoints {
            kind,
            source,
            destination,
        });
    }
    Ok(())
}

#[derive(Clone, PartialEq)]
enum EndpointIdentity<'a> {
    Alias(&'a str),
    Labels(Vec<&'a str>),
    Inline(Vec<(&'a str, &'a ValueType)>),
}

struct EdgeEndpoints<'a> {
    kind: EdgeTypeKind,
    source: EndpointIdentity<'a>,
    destination: EndpointIdentity<'a>,
}

fn resolve_catalog_endpoint<'a>(
    endpoint: &'a EdgeTypeEndpoint,
    aliases: &HashMap<&str, EndpointIdentity<'a>>,
) -> Result<EndpointIdentity<'a>, GqlError> {
    match endpoint {
        EdgeTypeEndpoint::Alias { name, span } => aliases
            .get(name.as_str())
            .cloned()
            .ok_or_else(|| validation_err(format!("Unknown endpoint node type alias '{name}'"), Some(span))),
        EdgeTypeEndpoint::Inline { filler, .. } => {
            validate_element_filler(filler.as_ref())?;
            let labels = catalog_key_labels(filler.as_ref(), None);
            Ok(if labels.is_empty() {
                EndpointIdentity::Inline(endpoint_properties(filler.as_ref()))
            } else {
                EndpointIdentity::Labels(labels)
            })
        }
    }
}

fn catalog_key_labels<'a>(filler: Option<&'a ElementTypeFiller>, name: Option<&'a str>) -> Vec<&'a str> {
    let explicit_keys = filler.and_then(|filler| filler.key_labels.as_ref());
    let mut keys = if let Some(keys) = explicit_keys {
        keys.items.iter().map(|label| label.name.as_str()).collect::<Vec<_>>()
    } else if let Some(name) = name {
        vec![name]
    } else {
        filler
            .and_then(|filler| filler.labels.as_ref())
            .into_iter()
            .flat_map(|labels| &labels.items)
            .map(|label| label.name.as_str())
            .collect()
    };
    keys.sort_unstable();
    keys
}

fn endpoint_properties(filler: Option<&ElementTypeFiller>) -> Vec<(&str, &ValueType)> {
    let mut properties: Vec<_> = filler
        .and_then(|filler| filler.property_types.as_ref())
        .into_iter()
        .flat_map(|spec| &spec.properties)
        .map(|property| (property.name.as_str(), &property.value_type))
        .collect();
    properties.sort_unstable_by_key(|(name, _)| *name);
    properties
}

fn validate_element_filler(filler: Option<&ElementTypeFiller>) -> Result<(), GqlError> {
    let Some(filler) = filler else { return Ok(()) };
    for (set, kind) in [(&filler.key_labels, "key label"), (&filler.labels, "label")] {
        if let Some(set) = set {
            let mut labels = HashSet::new();
            for label in &set.items {
                register_catalog_name(&mut labels, &label.name, kind, &label.span)?;
            }
        }
    }
    if let Some(properties) = &filler.property_types {
        validate_property_types_specification(properties)?;
    }
    Ok(())
}

pub(super) fn validate_property_types_specification(specification: &PropertyTypesSpecification) -> Result<(), GqlError> {
    let mut names = HashSet::new();
    for property in &specification.properties {
        register_catalog_name(&mut names, &property.name, "property type", &property.span)?;
    }
    Ok(())
}

fn register_catalog_name<'a>(names: &mut HashSet<&'a str>, name: &'a str, kind: &str, span: &Span) -> Result<(), GqlError> {
    if name.trim().is_empty() {
        return Err(validation_err(
            format!("Catalog {kind} name cannot be empty"),
            Some(span),
        ));
    }
    if !names.insert(name) {
        return Err(validation_err(format!("Duplicate {kind} '{name}'"), Some(span)));
    }
    Ok(())
}

pub(super) fn validate_yield_clause(yield_clause: &YieldClause) -> Result<(), GqlError> {
    if yield_clause.items.is_empty() {
        return Err(validation_err(
            "YIELD clause must contain at least one item".to_string(),
            Some(&yield_clause.span.clone()),
        ));
    }

    let mut output_names = HashSet::new();
    for item in &yield_clause.items {
        if item.column_name.trim().is_empty() {
            return Err(validation_err(
                "YIELD item name cannot be empty".to_string(),
                Some(&item.column_span),
            ));
        }

        let output_name = item.alias.as_deref().unwrap_or(&item.column_name).trim();
        let output_span = item.alias_span.as_ref().unwrap_or(&item.column_span);

        if output_name.is_empty() {
            return Err(validation_err("YIELD alias cannot be empty", Some(output_span)));
        }
        if !output_names.insert(output_name) {
            return Err(validation_err(
                format!("Duplicate YIELD output name: {output_name}"),
                Some(output_span),
            ));
        }
    }

    Ok(())
}
