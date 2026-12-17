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

use gql_rs::{
    DefaultGQLQueryAnalyzer, GQLQueryAnalyzer,
    ast::{CatalogStatement, Statement},
};

test_session_statement!(
    test_session_set_schema_struct,
    "SESSION SET SCHEMA CURRENT_SCHEMA",
    expected_set_count: 1,
    expected_reset_count: 0
);

test_session_statement!(
    test_session_set_graph_struct,
    "SESSION SET GRAPH $g = my_graph",
    expected_set_count: 1,
    expected_reset_count: 0
);

test_session_statement!(
    test_session_set_timezone_struct,
    "SESSION SET TIME ZONE 'America/New_York'",
    expected_set_count: 1,
    expected_reset_count: 0
);

test_session_statement!(
    test_session_set_parameter_value,
    "SESSION SET VALUE $v = 42",
    expected_set_count: 1,
    expected_reset_count: 0
);

test_session_statement!(
    test_session_reset_schema_struct,
    "SESSION RESET SCHEMA",
    expected_set_count: 0,
    expected_reset_count: 1
);

test_session_statement!(
    test_session_reset_graph_struct,
    "SESSION RESET GRAPH",
    expected_set_count: 0,
    expected_reset_count: 1
);

test_session_statement!(
    test_session_reset_timezone_struct,
    "SESSION RESET TIME ZONE",
    expected_set_count: 0,
    expected_reset_count: 1
);

test_session_statement!(
    test_session_reset_all_parameters_struct,
    "SESSION RESET ALL PARAMETERS",
    expected_set_count: 0,
    expected_reset_count: 1
);

test_session_statement!(
    test_session_mixed_set_reset,
    "SESSION SET GRAPH CURRENT_GRAPH SESSION RESET SCHEMA",
    expected_set_count: 1,
    expected_reset_count: 1
);

test_session_statement!(
    test_session_close_struct,
    "SESSION CLOSE",
    expected_set_count: 0,
    expected_reset_count: 0
);

#[test]
fn test_session_activity_followed_by_close_preserves_source_order() {
    use gql_rs::ast::{ProgramActivity, ProgramBody, SessionCommand, SessionResetClause, SessionResetTarget};

    let ast = gql_rs::analyze("SESSION SET SCHEMA CURRENT_SCHEMA SESSION RESET SESSION CLOSE").unwrap();
    let ProgramBody::Activity {
        activity: ProgramActivity::Session(activity),
        session_close: Some(close),
    } = &ast.body
    else {
        panic!("expected session activity followed by SESSION CLOSE");
    };
    let [
        SessionCommand::Set { span: set_span, .. },
        SessionCommand::Reset {
            span: reset_span,
            clause:
                SessionResetClause {
                    target: SessionResetTarget::Unspecified,
                    ..
                },
        },
    ] = activity.commands.as_slice()
    else {
        panic!("expected ordered SET and bare RESET");
    };
    assert!(set_span.end_col < reset_span.start_col);
    assert!(reset_span.end_col < close.span.start_col);
}

#[test]
fn session_parameters_and_reset_targets_keep_their_structure() {
    use gql_rs::ast::*;

    let ast = gql_rs::analyze(include_str!("../fixtures/ast/session/typed_commands_and_resets.gql")).unwrap();
    let ProgramBody::Activity {
        activity: ProgramActivity::Session(activity),
        session_close: Some(_),
    } = &ast.body
    else {
        panic!("expected session activity");
    };
    let [schema, zone, graph, table, value, resets @ ..] = activity.commands.as_slice() else {
        panic!("expected five set commands");
    };
    assert!(
        matches!(schema, SessionCommand::Set { clause: SessionSetClause::Schema {
        schema_reference: SchemaReference::Absolute { path },
        ..
    }, .. } if path == &["example", "social"])
    );
    assert!(
        matches!(zone, SessionCommand::Set { clause: SessionSetClause::TimeZone { value, .. }, .. } if value == "Europe/Rome")
    );

    fn parameter(command: &SessionCommand) -> &SessionSetParameterClause {
        let SessionCommand::Set {
            clause: SessionSetClause::Parameter(parameter),
            ..
        } = command
        else {
            panic!("expected a session parameter");
        };
        parameter
    }
    let graph = parameter(graph);
    assert!(graph.parameter_name.if_not_exists);
    assert_eq!(graph.parameter_name.parameter.name, "g");
    assert!(matches!(
        &graph.initializer,
        SessionParameterInitializer::Graph {
            property_graph_keyword: true,
            expression: GraphExpression {
                value: GraphExpressionValue::Current { property: true },
                ..
            },
        }
    ));
    let table = parameter(table);
    assert!(matches!(
        &table.declared_type,
        Some(SessionParameterType {
            marker: Some(PropertyTypeMarker::DoubleColon),
            ..
        })
    ));
    assert!(matches!(
        &table.initializer,
        SessionParameterInitializer::BindingTable {
            binding_keyword: true,
            ..
        }
    ));
    let value = parameter(value);
    assert!(matches!(
        &value.declared_type,
        Some(SessionParameterType {
            value_type: ValueType { not_null: true, .. },
            marker: Some(PropertyTypeMarker::Typed),
            ..
        })
    ));
    assert!(matches!(
        &value.initializer,
        SessionParameterInitializer::Value {
            expression: Expression::Binary(_),
            ..
        }
    ));

    let targets: Vec<_> = resets
        .iter()
        .map(|command| {
            let SessionCommand::Reset { clause, .. } = command else {
                panic!("expected reset")
            };
            &clause.target
        })
        .collect();
    assert!(matches!(targets.as_slice(), [
        SessionResetTarget::Unspecified,
        SessionResetTarget::ParametersOrCharacteristics { all: false, target: SessionResetCollectionTarget::Parameters },
        SessionResetTarget::ParametersOrCharacteristics { all: true, target: SessionResetCollectionTarget::Parameters },
        SessionResetTarget::ParametersOrCharacteristics { all: false, target: SessionResetCollectionTarget::Characteristics },
        SessionResetTarget::ParametersOrCharacteristics { all: true, target: SessionResetCollectionTarget::Characteristics },
        SessionResetTarget::Schema,
        SessionResetTarget::Graph { property_graph_keyword: true },
        SessionResetTarget::TimeZone,
        SessionResetTarget::Parameter { has_parameter_keyword: true, parameter: first },
        SessionResetTarget::Parameter { has_parameter_keyword: false, parameter: last },
    ] if first.name == "v" && last.name == "t"));
}

#[test]
fn session_initializer_validation_checks_known_types_and_scope() {
    for (source, message) in [
        ("SESSION SET VALUE $v :: INTEGER = 'text'", "cannot be initialized"),
        (
            "SESSION SET VALUE $v :: INTEGER NOT NULL = NULL",
            "cannot be initialized with NULL",
        ),
        ("SESSION SET VALUE $v = missing", "Unknown variable"),
        ("SESSION SET GRAPH $g = VARIABLE 1", "cannot be initialized"),
        (
            "SESSION SET TABLE $t :: TABLE { score INTEGER } = { RETURN 'text' AS score }",
            "table column 1 expects",
        ),
        (
            "SESSION SET TABLE $t :: TABLE { score INTEGER } = { RETURN 1, 2 }",
            "projects 2 columns",
        ),
    ] {
        gql_rs::parse(source).expect(source);
        let error = gql_rs::analyze(source).expect_err(source);
        assert!(error.to_string().contains(message), "{source}: {error}");
    }
    gql_rs::analyze("SESSION SET VALUE $v :: INTEGER = $external").unwrap();
}

test_graph_type_specification!(
    test_create_graph_type_single_node,
    "CREATE GRAPH TYPE simple { NODE TYPE Person }",
    expected_elements: 1
);

test_graph_type_specification!(
    test_create_graph_type_multiple_nodes,
    "CREATE GRAPH TYPE social { NODE TYPE Person, NODE TYPE Company }",
    expected_elements: 2
);

#[test]
fn test_catalog_create_schema_is_typed_not_raw() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE SCHEMA /myschemas/foo")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let first = block
        .statements
        .first()
        .expect("catalog block should contain one statement");

    assert!(
        matches!(first, CatalogStatement::CreateSchema(_)),
        "expected typed CreateSchema, got {:?}",
        first
    );
}

#[test]
fn test_catalog_create_graph_type_like_is_typed_not_raw() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH TYPE my_type LIKE CURRENT_GRAPH")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let first = block
        .statements
        .first()
        .expect("catalog block should contain one statement");

    assert!(
        matches!(first, CatalogStatement::CreateGraphType(_)),
        "expected typed CreateGraphType, got {:?}",
        first
    );
}

#[test]
fn test_create_graph_of_typed_reference_maps_to_of_typed_reference_clause() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH social_graph TYPED my_graph_type")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let Some(CatalogStatement::CreateGraph(create_graph)) = block.statements.first() else {
        panic!("expected CreateGraph statement");
    };

    assert!(matches!(
        &create_graph.graph_type_clause,
        gql_rs::ast::CreateGraphTypeClause::Of(gql_rs::ast::OfGraphTypeClause::TypedReference { .. })
    ));
}

fn nested_catalog_type(ast: &gql_rs::QueryAST) -> &gql_rs::ast::NestedGraphTypeSpecification {
    use gql_rs::ast::GraphTypeSourceClause;
    let Some(Statement::Catalog(block)) = ast.single_statement() else {
        panic!("expected catalog block")
    };
    let [CatalogStatement::CreateGraphType(create)] = block.statements.as_slice() else {
        panic!("expected CREATE GRAPH TYPE");
    };
    let GraphTypeSourceClause::NestedSpecification {
        nested_graph_type_specification,
        ..
    } = &create.source
    else {
        panic!("expected nested specification");
    };
    nested_graph_type_specification
}

#[test]
fn graph_type_preserves_label_sets_property_types_and_inline_endpoints() {
    use gql_rs::ast::{EdgeTypeDirection, EdgeTypeEndpoint, ElementTypeSpecification, PropertyTypeMarker, TypeSpec};
    let ast = gql_rs::analyze(
        "CREATE GRAPH TYPE social AS {\n\
           NODE TYPE Person (p LABEL Person IMPLIES LABELS Employee & Member {id :: INT NOT NULL, name TYPED STRING}),\n\
           DIRECTED EDGE TYPE Knows (p)-[LABEL Knows IMPLIES LABEL Relation {weight DECIMAL(8, 2) NOT NULL}]->\n\
             (LABEL Profile {tags LIST<STRING NOT NULL>[8] NOT NULL})\n\
         }",
    )
    .unwrap();
    let [
        ElementTypeSpecification::Node(node),
        ElementTypeSpecification::Edge(edge),
    ] = nested_catalog_type(&ast).element_type_specifications.as_slice()
    else {
        panic!("expected node and edge")
    };

    let filler = node.filler.as_ref().unwrap();
    assert_eq!(node.type_name.as_deref(), Some("Person"));
    assert_eq!(node.local_alias.as_deref(), Some("p"));
    assert_eq!(filler.key_labels.as_ref().unwrap().items[0].name, "Person");
    let labels: Vec<_> = filler
        .labels
        .as_ref()
        .unwrap()
        .items
        .iter()
        .map(|label| label.name.as_str())
        .collect();
    assert_eq!(labels, ["Employee", "Member"]);
    let [id, name] = filler.property_types.as_ref().unwrap().properties.as_slice() else {
        panic!("expected two properties")
    };
    assert_eq!(id.marker, Some(PropertyTypeMarker::DoubleColon));
    assert_eq!(name.marker, Some(PropertyTypeMarker::Typed));
    assert!(id.value_type.not_null);
    assert!(!name.value_type.not_null);
    assert!(id.span.end_col < name.span.start_col);

    assert_eq!(edge.direction, EdgeTypeDirection::PointingRight);
    assert!(matches!(&edge.source, EdgeTypeEndpoint::Alias { name, .. } if name == "p"));
    let EdgeTypeEndpoint::Inline {
        filler: Some(endpoint), ..
    } = &edge.destination
    else {
        panic!("expected inline endpoint");
    };
    assert_eq!(endpoint.labels.as_ref().unwrap().items[0].name, "Profile");
    let weight = &edge
        .filler
        .as_ref()
        .unwrap()
        .property_types
        .as_ref()
        .unwrap()
        .properties[0];
    assert!(matches!(
        weight.value_type.base,
        TypeSpec::Decimal {
            precision: Some(8),
            scale: Some(2)
        }
    ));
    assert!(weight.value_type.not_null);
    let tags = &endpoint.property_types.as_ref().unwrap().properties[0];
    assert!(tags.value_type.not_null);
    assert!(matches!(&tags.value_type.base, TypeSpec::List { element_type, max_length: Some(8) } if element_type.not_null));
}

#[test]
fn graph_type_preserves_source_and_destination_for_each_connector() {
    use gql_rs::ast::{EdgeTypeDirection::*, EdgeTypeEndpoint, EdgeTypeKind, ElementTypeSpecification};
    for (definition, expected, kind) in [
        (
            "DIRECTED EDGE TYPE E (s)-[:Link]->(d)",
            PointingRight,
            Some(EdgeTypeKind::Directed),
        ),
        ("EDGE TYPE E (d)<-[:Link]-(s)", PointingLeft, None),
        (
            "UNDIRECTED EDGE TYPE E (s)~[:Link]~(d)",
            Undirected,
            Some(EdgeTypeKind::Undirected),
        ),
        (
            "DIRECTED EDGE E CONNECTING (s TO d)",
            PointingRight,
            Some(EdgeTypeKind::Directed),
        ),
        (
            "DIRECTED EDGE E CONNECTING (s -> d)",
            PointingRight,
            Some(EdgeTypeKind::Directed),
        ),
        (
            "DIRECTED EDGE E CONNECTING (d <- s)",
            PointingLeft,
            Some(EdgeTypeKind::Directed),
        ),
        (
            "UNDIRECTED EDGE E CONNECTING (s TO d)",
            Undirected,
            Some(EdgeTypeKind::Undirected),
        ),
        (
            "UNDIRECTED EDGE E CONNECTING (s ~ d)",
            Undirected,
            Some(EdgeTypeKind::Undirected),
        ),
    ] {
        let source = format!("CREATE GRAPH TYPE social {{ {definition}, NODE Source AS s, NODE Destination AS d }}");
        let ast = gql_rs::analyze(&source).unwrap_or_else(|error| panic!("{source}: {error}"));
        let ElementTypeSpecification::Edge(edge) = &nested_catalog_type(&ast).element_type_specifications[0] else {
            panic!("expected edge declaration");
        };
        assert_eq!(edge.direction, expected, "{definition}");
        assert_eq!(edge.declared_kind, kind, "{definition}");
        assert!(matches!(&edge.source, EdgeTypeEndpoint::Alias { name, .. } if name == "s"));
        assert!(matches!(&edge.destination, EdgeTypeEndpoint::Alias { name, .. } if name == "d"));
    }
}

#[test]
fn graph_type_rejects_duplicate_declarations_and_bad_endpoint_references() {
    for (elements, expected) in [
        ("NODE Person AS p, NODE Person AS other", "Duplicate node type 'Person'"),
        (
            "NODE Person AS p, NODE Company AS p",
            "Duplicate local node type alias 'p'",
        ),
        (
            "(LABEL Person IMPLIES), (LABEL Person IMPLIES)",
            "Duplicate node type key label set",
        ),
        ("(LABELS Person & Person IMPLIES)", "Duplicate key label 'Person'"),
        ("(LABELS Person & Person)", "Duplicate label 'Person'"),
        ("(:Person {id INT, id STRING})", "Duplicate property type 'id'"),
        (
            "(:Person)-[:Knows]->(:Company {id INT, id STRING})",
            "Duplicate property type 'id'",
        ),
        (
            "NODE Person AS p, DIRECTED EDGE E CONNECTING (p TO missing)",
            "Unknown endpoint node type alias 'missing'",
        ),
        (
            "NODE Person AS p, UNDIRECTED EDGE E CONNECTING (p -> p)",
            "Declared edge kind conflicts",
        ),
        (
            "DIRECTED EDGE E (:Person)~[:Link]~(:Company)",
            "Declared edge kind conflicts",
        ),
        (
            "EDGE TYPE E (:Person)-[:Link]->(:Company), EDGE TYPE E (:Company)-[:Link]->(:Person)",
            "Duplicate edge type 'E'",
        ),
        (
            "(:Person)-[:Link]->(:Company), (:Company)<-[:Link]-(:Person)",
            "Duplicate endpoints",
        ),
        (
            "(:Person)~[:Link]~(:Company), (:Company)~[:Link]~(:Person)",
            "Duplicate endpoints",
        ),
    ] {
        let source = format!("CREATE GRAPH TYPE g {{ {elements} }}");
        let ast = gql_rs::parse(&source).unwrap_or_else(|error| panic!("{source}: {error}"));
        let error = ast.validate().expect_err(&source);
        assert!(error.message().contains(expected), "{source}: {error}");
        assert!(error.context().span.is_some(), "{source}: {error}");
    }
    for elements in [
        "NODE Person AS p, UNDIRECTED EDGE Knows CONNECTING (p ~ p)",
        "(:Person)-[:Link]->(:Company), (:Company)-[:Link]->(:Person)",
        "(:Person)-[:Link]->(:Company), (:Person)-[:Link]->(:Place)",
        "NODE Person LABEL Member, NODE Company LABEL Member",
    ] {
        let source = format!("CREATE GRAPH TYPE g {{ {elements} }}");
        assert!(gql_rs::analyze(&source).is_ok(), "{source}");
    }
}

#[test]
fn invalid_catalog_type_fails_the_whole_statement_block_at_build_time() {
    let source = "CREATE SCHEMA /valid\nCREATE GRAPH TYPE g { (:Person)-[:Knows {weight DECIMAL(3, 5)}]->(:Person) }";
    let error = gql_rs::parse(source).expect_err("a malformed catalog type must fail AST construction");
    assert_eq!(
        error.context().code.as_deref(),
        Some(gql_rs::GqlError::INVALID_TYPE_PARAMETER),
        "{error}"
    );
    assert_eq!(error.context().span.as_ref().unwrap().start_line, 2);
}

#[test]
fn test_create_graph_type_copy_of_maps_to_copy_of_source_clause() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH TYPE my_graph_type COPY OF base_graph_type")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let Some(CatalogStatement::CreateGraphType(create_graph_type)) = block.statements.first() else {
        panic!("expected CreateGraphType statement");
    };

    assert!(matches!(
        &create_graph_type.source,
        gql_rs::ast::GraphTypeSourceClause::CopyOf { .. }
    ));
}

#[test]
fn test_create_graph_type_like_maps_to_like_source_clause() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH TYPE my_graph_type LIKE CURRENT_GRAPH")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let Some(CatalogStatement::CreateGraphType(create_graph_type)) = block.statements.first() else {
        panic!("expected CreateGraphType statement");
    };

    assert!(matches!(
        &create_graph_type.source,
        gql_rs::ast::GraphTypeSourceClause::LikeGraph { .. }
    ));
}

#[test]
fn test_create_graph_type_nested_spec_maps_to_nested_source_clause() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH TYPE my_graph_type { NODE TYPE Person }")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let Some(CatalogStatement::CreateGraphType(create_graph_type)) = block.statements.first() else {
        panic!("expected CreateGraphType statement");
    };

    assert!(matches!(
        &create_graph_type.source,
        gql_rs::ast::GraphTypeSourceClause::NestedSpecification { .. }
    ));
}

#[test]
fn test_create_graph_type_as_nested_spec_maps_to_nested_source_clause() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("CREATE GRAPH TYPE my_graph_type AS { NODE TYPE Person }")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Catalog(block) = ast.single_statement().expect("single statement") else {
        panic!("expected catalog statement block");
    };

    let Some(CatalogStatement::CreateGraphType(create_graph_type)) = block.statements.first() else {
        panic!("expected CreateGraphType statement");
    };

    assert!(matches!(
        &create_graph_type.source,
        gql_rs::ast::GraphTypeSourceClause::NestedSpecification { .. }
    ));
}

#[test]
fn activity_close_span_excludes_eof_and_round_trips() {
    let query = "RETURN 1 SESSION CLOSE /* trailing comment */\n";
    let ast = gql_rs::analyze(query).expect("activity and close should analyze");
    assert_eq!(ast.span.start_col, 0);
    assert_eq!(ast.span.end_line, 1);
    assert_eq!(ast.span.end_col, "RETURN 1 SESSION CLOSE".len() as isize);
    let encoded = serde_json::to_value(&ast).unwrap();
    let decoded: gql_rs::ast::QueryAST = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
}

#[test]
fn close_does_not_hide_activity_validation_errors() {
    assert!(matches!(
        gql_rs::analyze("RETURN missing SESSION CLOSE"),
        Err(gql_rs::GqlError::Validation { .. })
    ));
}
