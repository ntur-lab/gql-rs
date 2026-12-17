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

use gql_rs::{DefaultGQLQueryAnalyzer, GQLQueryAnalyzer, GqlError, ast::model::*};

#[test]
fn test_path_quantifier_exact_maps_to_exact_quantifier() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->{2}(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(edge.quantifier, Some(PathQuantifier::Exact(2))));
}

#[test]
fn test_path_quantifier_at_least_maps_to_at_least_quantifier() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->{2,}(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(edge.quantifier, Some(PathQuantifier::AtLeast(2))));
}

#[test]
fn test_path_quantifier_at_most_maps_to_at_most_quantifier() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->{,5}(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(edge.quantifier, Some(PathQuantifier::AtMost(5))));
}

#[test]
fn test_path_quantifier_plus_maps_to_at_least_one() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->+(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(edge.quantifier, Some(PathQuantifier::AtLeast(1))));
}

#[test]
fn test_path_quantifier_star_maps_to_unbounded_range() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->*(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(edge.quantifier, Some(PathQuantifier::AtLeast(0))));
}

#[test]
fn test_path_quantifier_bounded_range_maps_to_range_quantifier() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e]->{2,5}(b) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let edge = pattern
        .elements
        .iter()
        .find_map(|element| match element {
            PatternElement::Edge(edge) => Some(edge),
            _ => None,
        })
        .expect("edge should exist");

    assert!(matches!(
        edge.quantifier,
        Some(PathQuantifier::Range { min: 2, max: 5 })
    ));
}

fn match_payload(ast: &QueryAST) -> &MatchClauseItem {
    let Some(Statement::Query(Query::Basic(query))) = ast.single_statement() else {
        panic!("expected a linear query");
    };
    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected a leading MATCH");
    };
    pattern
}

#[test]
fn parenthesized_quantifiers_apply_to_the_complete_operand() {
    for (suffix, expected) in [("?", PathQuantifier::Optional), ("+", PathQuantifier::AtLeast(1))] {
        let source = format!("MATCH ((a)-[e]->(b)-[f]->(c)){suffix} RETURN a");
        let ast = gql_rs::analyze(&source).unwrap();
        let [PatternElement::Quantified(path)] = match_payload(&ast).patterns[0].elements.as_slice() else {
            panic!("expected one quantified operand");
        };
        assert_eq!(path.quantifier, expected);
        let PatternElement::Group(group) = path.operand.as_ref() else {
            panic!("expected a group")
        };
        let [_, PatternElement::Edge(first), _, PatternElement::Edge(last), _] = group.pattern.elements.as_slice() else {
            panic!("expected two edges inside the group");
        };
        assert!(first.quantifier.is_none() && last.quantifier.is_none());
        assert_eq!(path.span.end_col, group.span.end_col + 1);
    }
}

#[test]
fn node_primary_quantifier_is_preserved() {
    let ast = gql_rs::analyze("MATCH (n)? RETURN n").unwrap();
    let [PatternElement::Quantified(path)] = match_payload(&ast).patterns[0].elements.as_slice() else {
        panic!("expected quantified node");
    };
    assert_eq!(path.quantifier, PathQuantifier::Optional);
    assert!(matches!(path.operand.as_ref(), PatternElement::Node(_)));
}

#[test]
fn group_preserves_local_mode_predicate_and_nested_alternation() {
    let ast =
        gql_rs::analyze("MATCH ((s = TRAIL (a)-[e]->(b) WHERE a.active) |+| ((c)-[f]->(d) | (x)-[g]->(y))){2} RETURN a")
            .unwrap();
    let [PatternElement::Quantified(path)] = match_payload(&ast).patterns[0].elements.as_slice() else {
        panic!("expected a quantified group");
    };
    let PatternElement::Group(group) = path.operand.as_ref() else {
        panic!("expected a group")
    };
    let alternatives = group.pattern.alternation.as_ref().unwrap();
    assert_eq!(alternatives.operator, PathAlternationOperator::MultisetAlternation);
    let [PatternElement::Group(first)] = alternatives.alternatives[0].as_slice() else {
        panic!("expected named subpath")
    };
    assert_eq!(first.pattern.variable.as_deref(), Some("s"));
    assert_eq!(first.pattern.path_mode, Some(PathMode::Trail));
    assert!(first.where_clause.is_some());
    let [PatternElement::Group(second)] = alternatives.alternatives[1].as_slice() else {
        panic!("expected nested union")
    };
    assert_eq!(
        second.pattern.alternation.as_ref().unwrap().operator,
        PathAlternationOperator::Union
    );
}

#[test]
fn graph_match_mode_keep_and_yield_have_separate_roles() {
    for (source, mode) in [
        ("REPEATABLE ELEMENTS", GraphMatchMode::RepeatableElements),
        ("DIFFERENT EDGES", GraphMatchMode::DifferentEdges),
    ] {
        let ast = gql_rs::analyze(&format!(
            "MATCH {source} p = TRAIL (a)-[e]->(b) KEEP ANY 2 WHERE b.active YIELD p RETURN p",
        ))
        .unwrap();
        let payload = match_payload(&ast);
        assert_eq!(payload.match_mode, Some(mode));
        assert_eq!(payload.patterns[0].path_mode, Some(PathMode::Trail));
        assert_eq!(
            payload.keep.as_ref().unwrap().path_search,
            Some(PathSearch::CountedAnyPaths {
                count: PathCount::Literal(2),
            })
        );
        assert_eq!(payload.yield_items.as_ref().unwrap()[0].variable, "p");
    }
}

#[test]
fn graph_pattern_yield_limits_exports_after_predicates() {
    assert!(gql_rs::analyze("LET prior = 1 MATCH (a)-[e]->(b) WHERE b.active YIELD a RETURN a, prior").is_ok());
    for (source, expected) in [
        ("MATCH (a)-[e]->(b) YIELD a RETURN b", "Unknown variable"),
        (
            "MATCH (a)-[e]->(b) YIELD missing RETURN a",
            "Unknown graph pattern YIELD variable",
        ),
        (
            "MATCH (a)-[e]->(b) YIELD a, a RETURN a",
            "Duplicate graph pattern YIELD variable",
        ),
        ("MATCH ((a)-[e]->(b) WHERE missing.active) RETURN a", "Unknown variable"),
        (
            "MATCH p = ((a)-[e]->(b) WHERE p IS NOT NULL) RETURN a",
            "Unknown variable",
        ),
        (
            "LET prior = 1 MATCH (a) YIELD prior RETURN a",
            "Unknown graph pattern YIELD variable",
        ),
    ] {
        let error = gql_rs::analyze(source).expect_err(source);
        assert!(error.to_string().contains(expected), "{source}: {error}");
    }
}

#[test]
fn subpath_markers_and_sibling_alternatives_are_out_of_scope() {
    for (source, expected) in [
        ("MATCH (s = (a)-[e]->(b)) YIELD s RETURN s", "subpath"),
        (
            "MATCH (s = (a)-[e]->(b) WHERE s IS NOT NULL) RETURN a",
            "Unknown variable",
        ),
        ("MATCH (s = (a)-[e]->(b)) RETURN s", "Unknown variable"),
        ("MATCH ((a WHERE b.active) | (b)) RETURN a", "Unknown variable"),
    ] {
        let error = gql_rs::analyze(source).expect_err(source);
        assert!(error.to_string().contains(expected), "{source}: {error}");
    }
}

#[test]
fn match_modes_and_keep_constrain_every_path() {
    for source in [
        "MATCH DIFFERENT EDGES (a)-[e]->+(b), (b)-[f]->+(c) RETURN a",
        "MATCH DIFFERENT EDGES (a)-[e]->(b), (a)-[e]->(b) RETURN e",
        "MATCH REPEATABLE ELEMENTS (a)-[e]->+(b), (b)-[f]->+(c) KEEP TRAIL RETURN a",
        "MATCH REPEATABLE ELEMENTS (a)-[e]->+(b), (b)-[f]->+(c) KEEP ANY SHORTEST WALK RETURN a",
        "MATCH ALL SHORTEST WALK PATHS (a)-[e]->(b) RETURN a",
        "MATCH REPEATABLE ELEMENTS (a)-[e]->{0,4294967295}(b) RETURN a",
    ] {
        gql_rs::analyze(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    }

    for (source, expected) in [
        (
            "MATCH REPEATABLE ELEMENTS TRAIL (a)-[e]->+(b), (b)-[f]->+(c) RETURN a",
            "unbounded REPEATABLE ELEMENTS",
        ),
        (
            "MATCH REPEATABLE ELEMENTS ((a)-[e]->(b))* KEEP ALL WALK RETURN a",
            "unbounded REPEATABLE ELEMENTS",
        ),
        ("MATCH (a), p = TRAIL (b) KEEP ACYCLIC RETURN p", "KEEP path mode"),
        (
            "MATCH (a), p = ANY (b) KEEP ALL RETURN p",
            "KEEP cannot be combined with a path search prefix",
        ),
        (
            "MATCH ANY (a) KEEP TRAIL RETURN a",
            "KEEP cannot be combined with a path search prefix",
        ),
        (
            "MATCH (a), (b)-[e]->(b) KEEP ACYCLIC RETURN a",
            "forbids repeating node",
        ),
        (
            "MATCH ACYCLIC ((a)-[e]->(b)-[f]->(a)) RETURN a",
            "forbids repeating node",
        ),
        ("MATCH ACYCLIC (WALK (a)-[e]->(a)) RETURN a", "forbids repeating node"),
        ("MATCH WALK (ACYCLIC (a)-[e]->(a)) RETURN a", "forbids repeating node"),
    ] {
        let error = gql_rs::analyze(source).expect_err(source);
        assert!(error.to_string().contains(expected), "{source}: {error}");
    }
}

#[test]
fn graph_pattern_alternatives_and_groups_preserve_binding_types() {
    for source in [
        "MATCH ((a WHERE later.active) | (b))-(later) RETURN a, b",
        "MATCH ((a)-[e]->(b) | (a)-[f]->(c)) RETURN ELEMENT_ID(a)",
        "MATCH (a)? RETURN ELEMENT_ID(a)",
        "MATCH ((a)-[e]->(b) WHERE ELEMENT_ID(e) IS NOT NULL){1,3} YIELD e RETURN SIZE(e)",
        "MATCH (a)-[e WHERE ELEMENT_ID(e) IS NOT NULL]->{1,3}(b) YIELD a, e SET a.total = SIZE(e) FINISH",
        "MATCH -[e]->(b) RETURN e",
        "MATCH (a)-[e]-> RETURN e",
    ] {
        gql_rs::analyze(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    }
    for (source, expected) in [
        ("MATCH ((a) | ()-[a]->()) RETURN a", "Conflicting declaration"),
        (
            "MATCH ((a)-[e]->(b) | (a)-[e]->{1,2}(c)) RETURN e",
            "Conflicting declaration",
        ),
        ("MATCH ((a) | (b))-(a) RETURN a", "Conflicting declaration"),
        (
            "MATCH ((a)-[e]->{1,2}(b)){2} RETURN a",
            "cannot contain another repetition",
        ),
        (
            "MATCH ((a)-[e]->(b) | (c)){2} RETURN a",
            "contain an edge in every alternative",
        ),
        ("MATCH (a){2} RETURN a", "contain an edge in every alternative"),
        ("MATCH (a)-[e]->{1,3}(b) YIELD e RETURN ELEMENT_ID(e)", "ELEMENT_ID"),
        ("MATCH (a)-[e]->{1,3}(b) YIELD e SET e.active = TRUE FINISH", "SET"),
        ("MATCH (a)-[e]->(b) YIELD a SET b.active = TRUE FINISH", "b"),
    ] {
        let error = gql_rs::analyze(source).expect_err(source);
        assert!(matches!(error, GqlError::Validation { .. }), "{source}: {error}");
        assert!(error.to_string().contains(expected), "{source}: {error}");
    }
}

#[test]
fn graph_yield_aliases_are_syntax_errors_and_duplicate_has_item_span() {
    assert!(matches!(
        gql_rs::parse("MATCH (a) YIELD a AS x RETURN x"),
        Err(GqlError::Parse { .. })
    ));
    let error = gql_rs::analyze("MATCH (a) YIELD a,\n a RETURN a").unwrap_err();
    let GqlError::Validation { context, .. } = error else {
        panic!("{error}")
    };
    let span = context.span.unwrap();
    assert_eq!((span.start_line, span.start_col, span.end_col), (2, 1, 2));
}

#[test]
fn test_path_mode_cycle_constraint_acyclic_self_loop() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    let result = analyzer.exec("MATCH ACYCLIC (n)-[e]->(n) RETURN n");

    match result {
        Err(GqlError::Validation { message: msg, .. }) => {
            assert!(
                msg.contains("forbids repeating node"),
                "Unexpected validation error: {}",
                msg
            );
        }
        other => panic!("Expected validation error, got: {:?}", other),
    }
}

#[test]
fn test_path_quantifier_rejects_invalid_range_bounds() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    let result = analyzer.exec("MATCH (n)-[]->{5,2}(m) RETURN n, m");

    match result {
        Err(GqlError::Validation { message: msg, .. }) => {
            assert!(
                msg.contains("lower bound 5 is greater than upper bound 2"),
                "Unexpected validation error: {}",
                msg
            );
        }
        other => panic!("Expected validation error, got: {:?}", other),
    }
}

#[test]
fn simple_and_acyclic_allow_open_quantifiers() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    assert!(analyzer.exec("MATCH SIMPLE (n)-[]->{1,}(m) RETURN n, m").is_ok());
    assert!(analyzer.exec("MATCH ACYCLIC ((a)-[e]->(b))+ RETURN a").is_ok());
    assert!(analyzer.exec("MATCH SIMPLE (n)-[]->+(n) RETURN n").is_ok());
    assert!(analyzer.exec("MATCH ACYCLIC (n)-[]->?(n) RETURN n").is_ok());
}

fn simplified_expression(ast: &QueryAST) -> &SimplifiedPathExpression {
    let [PatternElement::Simplified(path)] = match_payload(ast).patterns[0].elements.as_slice() else {
        panic!("expected a simplified path");
    };
    &path.expression
}

#[test]
fn simplified_conjunction_preserves_negation_and_direction() {
    use SimplifiedPathExpression::*;
    let ast = gql_rs::analyze("MATCH -/ Person & !Employee /-> RETURN 1").unwrap();
    let Conjunction { left, right, .. } = simplified_expression(&ast) else {
        panic!("expected conjunction")
    };
    assert!(matches!(left.as_ref(), Edge { label, .. } if label == "Person"));
    let Negated { operand, .. } = right.as_ref() else {
        panic!("expected negation")
    };
    assert!(matches!(operand.as_ref(), Edge { label, .. } if label == "Employee"));
}

#[test]
fn simplified_group_retains_union_under_its_quantifier() {
    use SimplifiedPathExpression::*;
    let ast = gql_rs::analyze("MATCH -/ (Person|Employee)+ /-> RETURN 1").unwrap();
    let Quantified {
        operand,
        quantifier: PathQuantifier::AtLeast(1),
        ..
    } = simplified_expression(&ast)
    else {
        panic!("expected quantified simplified operand");
    };
    let Group { expression, .. } = operand.as_ref() else {
        panic!("expected simplified group")
    };
    assert!(
        matches!(expression.as_ref(), Alternation { operator: PathAlternationOperator::Union, operands, .. }
        if operands.len() == 2)
    );
}

#[test]
fn simplified_multihop_alternation_retains_branch_pairs() {
    use SimplifiedPathExpression::*;
    for (operator, expected) in [
        ("|", PathAlternationOperator::Union),
        ("|+|", PathAlternationOperator::MultisetAlternation),
    ] {
        let ast = gql_rs::analyze(&format!(
            "MATCH -/ Person Employee {operator} Customer Supplier /-> RETURN 1"
        ))
        .unwrap();
        let Alternation { operator, operands, .. } = simplified_expression(&ast) else {
            panic!("expected alternation")
        };
        assert_eq!(*operator, expected);
        for (operand, labels) in operands.iter().zip([["Person", "Employee"], ["Customer", "Supplier"]]) {
            let Concatenation { operands: edges, .. } = operand else {
                panic!("expected a two-hop operand")
            };
            assert!(
                matches!(&edges[..], [Edge { label: first, .. }, Edge { label: last, .. }]
                if first == labels[0] && last == labels[1])
            );
        }
    }
}

#[test]
fn simplified_directions_preserve_defaults_and_overrides() {
    use EdgeDirection::*;
    for (open, close, expected) in [
        ("<-/ ", " /-", Incoming),
        ("~/ ", " /~", Undirected),
        ("-/ ", " /->", Outgoing),
        ("<~/ ", " /~", IncomingOrUndirected),
        ("~/ ", " /~>", UndirectedOrOutgoing),
        ("<-/ ", " /->", Both),
        ("-/ ", " /-", Any),
    ] {
        let ast = gql_rs::analyze(&format!("MATCH {open}Knows{close} RETURN 1")).unwrap();
        let [PatternElement::Simplified(path)] = match_payload(&ast).patterns[0].elements.as_slice() else {
            panic!("expected simplified path");
        };
        assert_eq!(path.default_direction, expected);
    }
    for (source, expected) in [
        ("<Knows", Incoming),
        ("~Knows", Undirected),
        ("Knows>", Outgoing),
        ("<~Knows", IncomingOrUndirected),
        ("~Knows>", UndirectedOrOutgoing),
        ("<Knows>", Both),
        ("-Knows", Any),
    ] {
        let ast = gql_rs::analyze(&format!("MATCH -/ {source} /-> RETURN 1")).unwrap();
        let SimplifiedPathExpression::DirectionOverride { direction, operand, .. } = simplified_expression(&ast) else {
            panic!("expected direction override for {source}");
        };
        assert_eq!(*direction, expected);
        assert!(matches!(operand.as_ref(), SimplifiedPathExpression::Edge { label, .. } if label == "Knows"));
    }
}

#[test]
fn ordinary_edges_preserve_full_and_abbreviated_directions() {
    use EdgeDirection::*;
    for (full, abbreviated, expected) in [
        ("<-[e]-", "<-", Incoming),
        ("~[e]~", "~", Undirected),
        ("-[e]->", "->", Outgoing),
        ("<~[e]~", "<~", IncomingOrUndirected),
        ("~[e]~>", "~>", UndirectedOrOutgoing),
        ("<-[e]->", "<->", Both),
        ("-[e]-", "-", Any),
    ] {
        for edge_source in [full, abbreviated] {
            let ast = gql_rs::analyze(&format!("MATCH (a){edge_source}(b) RETURN a")).unwrap();
            let [_, PatternElement::Edge(edge), _] = match_payload(&ast).patterns[0].elements.as_slice() else {
                panic!("expected edge for {edge_source}");
            };
            assert_eq!(edge.direction, expected);
        }
    }

    let ast = gql_rs::analyze("MATCH (a)-[e {text: '->'}]-(b) RETURN a").unwrap();
    let [_, PatternElement::Edge(edge), _] = match_payload(&ast).patterns[0].elements.as_slice() else {
        panic!("expected an edge");
    };
    assert_eq!(edge.direction, Any);
}

#[test]
fn exists_accepts_a_bare_graph_pattern() {
    assert!(gql_rs::analyze("MATCH (n) WHERE EXISTS { (n)-[:KNOWS]->() } RETURN n").is_ok());
}

#[test]
fn test_exists_optional_block_preserves_all_nested_matches() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (n) WHERE EXISTS { OPTIONAL { MATCH (a:Person) MATCH (b:Movie) } } RETURN n")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH")
    };
    let filter_clause = pattern.where_clause.as_ref().expect("expected MATCH predicate");

    let Expression::Subquery(subquery_expr) = &filter_clause.condition else {
        panic!("expected EXISTS to map to subquery expression");
    };
    assert!(subquery_expr.is_exists, "EXISTS subquery flag should be true");

    let Query::Basic(exists_query) = subquery_expr.query.as_ref() else {
        panic!("expected EXISTS subquery to be a basic query");
    };

    let [QueryClause::Match(MatchClause::Optional { matches, .. })] = exists_query.pipeline.as_slice() else {
        panic!("expected one optional block");
    };
    assert!(matches!(
        matches.as_slice(),
        [MatchClause::Required { .. }, MatchClause::Required { .. }]
    ));
}

#[test]
fn test_path_pattern_union_sets_alternation_metadata() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e1]->(b) | (c)-[e2]->(d) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let alternation = pattern.alternation.as_ref().expect("expected alternation metadata");

    assert_eq!(alternation.operator, PathAlternationOperator::Union);
    assert_eq!(alternation.alternatives.len(), 2);
}

#[test]
fn test_path_pattern_multiset_sets_alternation_metadata() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec("MATCH (a)-[e1]->(b) |+| (c)-[e2]->(d) RETURN a")
        .expect("query should parse");

    let ast = analyzer.get_ast().expect("ast must be available");
    let Statement::Query(Query::Basic(query)) = ast.single_statement().expect("single statement") else {
        panic!("expected basic query statement");
    };

    let Some(QueryClause::Match(MatchClause::Required { pattern, .. })) = query.pipeline.first() else {
        panic!("expected MATCH as first pipeline step");
    };

    let pattern = pattern.patterns.first().expect("pattern should exist");

    let alternation = pattern.alternation.as_ref().expect("expected alternation metadata");

    assert_eq!(alternation.operator, PathAlternationOperator::MultisetAlternation);
    assert_eq!(alternation.alternatives.len(), 2);
}

fn basic_pipeline(query: &str) -> Vec<QueryClause> {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    analyzer
        .exec(query)
        .unwrap_or_else(|error| panic!("query: {query}, error: {error}"));
    let ast = analyzer.get_ast().expect("ast must be available");
    let Some(Statement::Query(Query::Basic(query))) = ast.single_statement() else {
        panic!("expected basic query statement");
    };
    query.pipeline.clone()
}

#[test]
fn optional_match_block_is_one_pipeline_step() {
    let block = basic_pipeline("MATCH (a) OPTIONAL { MATCH (a)-[r]->(b) MATCH (b)-[s]->(c) } RETURN a, b, c");
    let separate = basic_pipeline("MATCH (a) OPTIONAL MATCH (a)-[r]->(b) OPTIONAL MATCH (b)-[s]->(c) RETURN a, b, c");
    assert!(matches!(block.as_slice(), [
        QueryClause::Match(MatchClause::Required { .. }),
        QueryClause::Match(MatchClause::Optional { matches, .. }),
    ] if matches!(matches.as_slice(), [MatchClause::Required { .. }, MatchClause::Required { .. }])));
    assert!(matches!(separate.as_slice(), [
        QueryClause::Match(MatchClause::Required { .. }),
        QueryClause::Match(MatchClause::Optional { matches: first, .. }),
        QueryClause::Match(MatchClause::Optional { matches: second, .. }),
    ] if first.len() == 1 && second.len() == 1));
}

#[test]
fn single_match_optional_forms_have_the_same_ast_shape() {
    fn remove_spans(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("span");
                fields.values_mut().for_each(remove_spans);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(remove_spans),
            _ => {}
        }
    }

    let ast_shape = |query| {
        let mut ast = serde_json::to_value(gql_rs::analyze(query).unwrap()).unwrap();
        remove_spans(&mut ast);
        ast
    };
    let plain = ast_shape("OPTIONAL MATCH (a) WHERE a.active RETURN a");
    for query in [
        "OPTIONAL { MATCH (a) WHERE a.active } RETURN a",
        "OPTIONAL ( MATCH (a) WHERE a.active ) RETURN a",
    ] {
        assert_eq!(plain, ast_shape(query));
    }
}

#[test]
fn optional_block_validates_predicates_and_yield_in_order() {
    let pipeline = basic_pipeline(
        "MATCH (a) OPTIONAL {
            MATCH (a)-[r]->(b) WHERE b.active
            OPTIONAL (MATCH (b)-[s]->(c) WHERE r.active)
        } RETURN a, b, c",
    );
    let QueryClause::Match(MatchClause::Optional { matches, .. }) = &pipeline[1] else {
        panic!("expected an optional block");
    };
    assert!(matches!(matches.as_slice(), [
        MatchClause::Required { pattern, .. },
        MatchClause::Optional { matches, .. },
    ] if pattern.where_clause.is_some()
        && matches!(matches.as_slice(), [MatchClause::Required { pattern, .. }] if pattern.where_clause.is_some())));

    for (query, name) in [
        ("OPTIONAL { MATCH (b) WHERE c.active MATCH (c) } RETURN b", "c"),
        (
            "OPTIONAL { MATCH (b)-[r]->(c) YIELD b MATCH (b) WHERE r.active } RETURN b",
            "r",
        ),
        ("OPTIONAL { MATCH (b)-[r]->(c) YIELD b MATCH (b) } RETURN c", "c"),
    ] {
        let error = gql_rs::analyze(query).expect_err(query);
        assert!(matches!(error, GqlError::Validation { .. }), "{query}: {error}");
        assert!(
            error.to_string().contains(&format!("Unknown variable '{name}'")),
            "{query}: {error}"
        );
    }
}

#[test]
fn optional_match_keeps_its_where_clause_inside_the_match() {
    let pipeline =
        basic_pipeline("MATCH (n) WHERE n.name = 'a' OPTIONAL MATCH (n)-[r]-(m) WHERE m.name = 'b' RETURN n, r, m");

    let [
        QueryClause::Match(MatchClause::Required { pattern: mandatory, .. }),
        QueryClause::Match(MatchClause::Optional { matches, .. }),
    ] = pipeline.as_slice()
    else {
        panic!("expected MATCH and OPTIONAL MATCH, got {pipeline:?}");
    };
    assert!(mandatory.where_clause.is_some());
    let [MatchClause::Required { pattern, .. }] = matches.as_slice() else {
        panic!("expected a block of one");
    };
    let where_clause = pattern
        .where_clause
        .as_ref()
        .expect("OPTIONAL MATCH must keep its WHERE clause");
    assert!(matches!(where_clause.condition, Expression::Binary(_)));
}

#[test]
fn filter_after_optional_match_stays_a_filter_step() {
    let pipeline = basic_pipeline("MATCH (n) OPTIONAL MATCH (n)-[r]-(m) FILTER m.name = 'b' RETURN n");

    let QueryClause::Match(MatchClause::Optional { matches, .. }) = &pipeline[1] else {
        panic!("expected an optional block");
    };
    assert!(matches!(matches.as_slice(), [MatchClause::Required { pattern, .. }] if pattern.where_clause.is_none()));
    assert!(matches!(&pipeline[2], QueryClause::Filter(_)));
}

#[test]
fn optional_match_where_is_validated() {
    let mut analyzer = DefaultGQLQueryAnalyzer::new();
    let result = analyzer.exec("MATCH (n) OPTIONAL MATCH (n)-[r]-(m) WHERE x.name = 'b' RETURN n");
    assert!(
        matches!(result, Err(GqlError::Validation { .. })),
        "undeclared variable must be rejected, got {result:?}"
    );
    assert!(
        analyzer
            .exec("MATCH (n) OPTIONAL MATCH (n)-[r]-(m) WHERE count(m) > 1 RETURN n")
            .is_err(),
        "aggregates are not allowed in WHERE"
    );
}
