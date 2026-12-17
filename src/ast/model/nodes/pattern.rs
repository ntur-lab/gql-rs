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
use crate::ast::model::Span;
use serde::{Deserialize, Serialize};

/// Represents a pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathPattern {
    /// Optional path variable binding.
    pub variable: Option<String>,
    /// Optional path mode constraint.
    pub path_mode: Option<PathMode>,
    /// Optional path search strategy.
    pub path_search: Option<PathSearch>,
    /// Optional alternation metadata.
    pub alternation: Option<PathAlternation>,
    /// Ordered elements for a non-alternating path.
    pub elements: Vec<PatternElement>,
    /// Source range covered by this AST node.
    pub span: Span,
}

impl PathPattern {
    pub(crate) fn transaction_intent(&self) -> TransactionIntent {
        if let Some(alternation) = &self.alternation {
            TransactionIntent::combine(
                alternation
                    .alternatives
                    .iter()
                    .flatten()
                    .map(PatternElement::transaction_intent),
            )
        } else {
            TransactionIntent::combine(self.elements.iter().map(PatternElement::transaction_intent))
        }
    }
}

/// Represents explicit alternation metadata for a path pattern expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathAlternation {
    /// Alternation operator.
    pub operator: PathAlternationOperator,
    /// Alternative element sequences.
    pub alternatives: Vec<Vec<PatternElement>>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents the alternation operator used in a path expression.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathAlternationOperator {
    /// Union alternation.
    Union,
    /// Multiset alternation.
    MultisetAlternation,
}

/// Represents the different path search strategies.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathSearch {
    /// ALL paths.
    All,
    /// ANY path.
    Any,
    /// ANY with an explicit path count.
    CountedAnyPaths { count: PathCount },
    /// SHORTEST path.
    Shortest,
    /// ALL SHORTEST paths.
    AllShortest,
    /// ANY SHORTEST path.
    AnyShortest,
    /// SHORTEST with path count.
    CountedShortestPaths {
        /// Optional number of shortest paths.
        count: Option<PathCount>,
    },
    /// SHORTEST with group count.
    CountedShortestGroups {
        /// Optional number of shortest groups.
        groups: Option<PathCount>,
    },
}

/// A literal or parameterized path search count.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathCount {
    Literal(u64),
    Parameter(String),
}

/// Represents the different path modes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathMode {
    /// WALK mode.
    Walk,
    /// TRAIL mode.
    Trail,
    /// SIMPLE mode.
    Simple,
    /// ACYCLIC mode.
    Acyclic,
}

/// Represents an element in a Path pattern,
/// including element patterns and recursive path operands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PatternElement {
    /// Node element.
    Node(Node),
    /// Edge element.
    Edge(Edge),
    Group(PathGroup),
    Quantified(QuantifiedPath),
    Simplified(SimplifiedPath),
}

impl PatternElement {
    pub(crate) fn transaction_intent(&self) -> TransactionIntent {
        let (labels, properties, condition) = match self {
            Self::Node(node) => (&node.labels, &node.properties, &node.where_clause),
            Self::Edge(edge) => (&edge.labels, &edge.properties, &edge.where_clause),
            Self::Group(group) => {
                return group.pattern.transaction_intent().merge(
                    group
                        .where_clause
                        .as_ref()
                        .map_or(TransactionIntent::ReadOnly, |predicate| {
                            predicate.condition.transaction_intent()
                        }),
                );
            }
            Self::Quantified(path) => return path.operand.transaction_intent(),
            Self::Simplified(_) => return TransactionIntent::ReadOnly,
        };
        TransactionIntent::combine(
            labels
                .iter()
                .chain(condition.as_deref())
                .chain(
                    properties
                        .iter()
                        .flat_map(|map| map.properties.iter().map(|item| &item.value)),
                )
                .map(Expression::transaction_intent),
        )
    }
}

/// A parenthesized subpath, with its own optional variable, mode and predicate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathGroup {
    pub pattern: PathPattern,
    pub where_clause: Option<WhereClause>,
    pub span: Span,
}

/// A quantifier applied to a complete path primary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantifiedPath {
    pub operand: Box<PatternElement>,
    pub quantifier: PathQuantifier,
    pub span: Span,
}

/// A simplified path expression with its operator hierarchy intact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimplifiedPath {
    pub default_direction: EdgeDirection,
    pub expression: SimplifiedPathExpression,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimplifiedPathExpression {
    Edge {
        label: String,
        span: Span,
    },
    DirectionOverride {
        direction: EdgeDirection,
        operand: Box<Self>,
        span: Span,
    },
    Group {
        expression: Box<Self>,
        span: Span,
    },
    Negated {
        operand: Box<Self>,
        span: Span,
    },
    Quantified {
        operand: Box<Self>,
        quantifier: PathQuantifier,
        span: Span,
    },
    Concatenation {
        operands: Vec<Self>,
        span: Span,
    },
    Conjunction {
        left: Box<Self>,
        right: Box<Self>,
        span: Span,
    },
    Alternation {
        operator: PathAlternationOperator,
        operands: Vec<Self>,
        span: Span,
    },
}

/// Represents a node in a Path pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    /// Optional node identifier.
    pub id: Option<String>,
    /// Optional node label expression.
    pub labels: Option<Expression>,
    /// Optional node properties.
    pub properties: Option<PropertyMap>,
    /// Optional node-local WHERE predicate.
    pub where_clause: Option<Box<Expression>>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents an edge in a Path pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    /// Optional edge identifier.
    pub id: Option<String>,
    /// Optional edge label expression.
    pub labels: Option<Expression>,
    /// Optional edge properties.
    pub properties: Option<PropertyMap>,
    /// Optional edge-local WHERE predicate.
    pub where_clause: Option<Box<Expression>>,
    /// Edge direction.
    pub direction: EdgeDirection,
    /// Optional path quantifier.
    pub quantifier: Option<PathQuantifier>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents the different directions that can be specified for an edge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EdgeDirection {
    /// Outgoing edge.
    Outgoing,
    /// Incoming edge.
    Incoming,
    /// Either incoming or outgoing.
    Both,
    /// Undirected edge.
    Undirected,
    IncomingOrUndirected,
    UndirectedOrOutgoing,
    /// Any direction, including undirected edges.
    Any,
}

/// Represents the different quantifiers that can be specified for variable-length paths.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathQuantifier {
    /// Optional quantifier (`?`).
    Optional,
    /// Exact repetition count.
    Exact(u32),
    /// Inclusive repetition range.
    Range {
        /// Minimum repetition count.
        min: u32,
        /// Maximum repetition count.
        max: u32,
    },
    /// Minimum repetition count.
    AtLeast(u32),
    /// Maximum repetition count.
    AtMost(u32),
}

/// Represents a map of properties for a node or edge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyMap {
    /// Property assignments.
    pub properties: Vec<PropertyItem>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a property item in a property map.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyItem {
    /// Property key.
    pub key: String,
    /// Property value expression.
    pub value: Expression,
    /// Source range covered by this AST node.
    pub span: Span,
}
