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

/// Represents an INSERT statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsertStatement {
    /// Path patterns to insert.
    pub patterns: Vec<PathPattern>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a SET statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetStatement {
    /// SET items to apply.
    pub items: Vec<SetItem>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents an item in a SET statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SetItem {
    /// Property assignment.
    Property {
        /// Target property access.
        property: PropertyAccess,
        /// Assigned value expression.
        value: Expression,
        /// Source span for the assignment.
        span: Span,
    },
    /// Variable assignment.
    Variable {
        /// Target variable name.
        variable: String,
        /// Assigned value expression.
        value: Expression,
        /// Source span for the variable assignment.
        span: Span,
    },
    /// Label assignment.
    Label {
        /// Target variable name.
        variable: String,
        /// Label expression to assign.
        labels: Expression,
        /// Source span for the label assignment.
        span: Span,
    },
}

/// Represents a REMOVE statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveStatement {
    /// REMOVE items to apply.
    pub remove_clause: Vec<RemoveItem>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents an item in a REMOVE statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoveItem {
    /// Property removal.
    Property {
        /// Property access identifying the property to remove.
        property: PropertyAccess,
        /// Source range covered by this AST node.
        span: Span,
    },
    /// Label removal.
    Label {
        /// Target variable name.
        variable: String,
        /// Label expression to remove.
        labels: Expression,
        /// Source range covered by this AST node.
        span: Span,
    },
    /// Variable removal.
    Variable {
        /// Name of the variable to remove.
        name: String,
        /// Source range covered by this AST node.
        span: Span,
    },
}

/// Represents the modifier applied to a DELETE statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteMode {
    /// No explicit modifier was present in the source.
    Unspecified,
    /// DETACH DELETE was requested.
    Detach,
    /// NODETACH DELETE was requested.
    NoDetach,
}

/// Represents the DELETE payload (target expressions and delete mode).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteClause {
    /// Expressions identifying values to delete.
    pub expressions: Vec<Expression>,
    /// Modifier explicitly provided for the DELETE operation.
    pub mode: DeleteMode,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a DELETE statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteStatement {
    /// DELETE payload.
    pub delete_clause: DeleteClause,
    /// Source range covered by this AST node.
    pub span: Span,
}

impl InsertStatement {
    pub(super) fn transaction_intent(&self) -> TransactionIntent {
        TransactionIntent::DataWrite.merge(TransactionIntent::combine(
            self.patterns.iter().map(PathPattern::transaction_intent),
        ))
    }
}

impl SetStatement {
    pub(super) fn transaction_intent(&self) -> TransactionIntent {
        TransactionIntent::DataWrite.merge(TransactionIntent::combine(self.items.iter().map(|item| match item {
            SetItem::Property { value, .. } | SetItem::Variable { value, .. } => value.transaction_intent(),
            SetItem::Label { labels, .. } => labels.transaction_intent(),
        })))
    }
}

impl RemoveStatement {
    pub(super) fn transaction_intent(&self) -> TransactionIntent {
        TransactionIntent::DataWrite.merge(TransactionIntent::combine(self.remove_clause.iter().filter_map(
            |item| match item {
                RemoveItem::Label { labels, .. } => Some(labels.transaction_intent()),
                _ => None,
            },
        )))
    }
}

impl DeleteStatement {
    pub(super) fn transaction_intent(&self) -> TransactionIntent {
        TransactionIntent::DataWrite.merge(TransactionIntent::combine(
            self.delete_clause
                .expressions
                .iter()
                .map(Expression::transaction_intent),
        ))
    }
}

/// Represents a YIELD clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldClause {
    /// YIELD projection items.
    pub items: Vec<YieldItem>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents an item in a YIELD clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldItem {
    /// Source column name.
    pub column_name: String,
    /// Source range of the column name.
    pub column_span: Span,
    /// Optional alias.
    pub alias: Option<String>,
    /// Source range of the alias name.
    pub alias_span: Option<Span>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// A required match or a block evaluated as a single optional match.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MatchClause {
    Required {
        pattern: MatchClauseItem,
        span: Span,
    },
    /// Plain OPTIONAL MATCH is a block with one required match.
    Optional {
        matches: Vec<MatchClause>,
        span: Span,
    },
}

impl MatchClause {
    pub(crate) fn transaction_intent(&self) -> TransactionIntent {
        match self {
            Self::Required { pattern, .. } => {
                TransactionIntent::combine(pattern.patterns.iter().map(PathPattern::transaction_intent)).merge(
                    pattern
                        .where_clause
                        .as_ref()
                        .map_or(TransactionIntent::ReadOnly, |predicate| {
                            predicate.condition.transaction_intent()
                        }),
                )
            }
            Self::Optional { matches, .. } => TransactionIntent::combine(matches.iter().map(Self::transaction_intent)),
        }
    }
}

/// Represents a pattern in a MATCH clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchClauseItem {
    /// Path patterns to match.
    pub patterns: Vec<PathPattern>,
    /// Explicit graph match mode, if supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_mode: Option<GraphMatchMode>,
    /// Pattern-wide KEEP prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<KeepClause>,
    /// Predicate evaluated before exporting graph pattern bindings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub where_clause: Option<WhereClause>,
    /// Explicit list of bindings produced by this graph pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_items: Option<Vec<GraphPatternYieldItem>>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Records which element bindings may be reused by a graph match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphMatchMode {
    RepeatableElements,
    DifferentEdges,
}

/// A KEEP clause applies a path prefix at graph-pattern level.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeepClause {
    pub path_mode: Option<PathMode>,
    pub path_search: Option<PathSearch>,
    pub span: Span,
}

/// An element or path binding selected by graph-pattern YIELD.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPatternYieldItem {
    pub variable: String,
    pub span: Span,
}

/// Represents a WHERE clause in a query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhereClause {
    /// WHERE condition expression.
    pub condition: Expression,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a RETURN clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnClause {
    /// DISTINCT/ALL qualifier.
    pub distinct: DistinctQualifier,
    /// Projected wildcard or explicit return items.
    pub projection: ReturnProjection,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents the projection selected by a RETURN clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "items", rename_all = "snake_case")]
pub enum ReturnProjection {
    /// Projects every variable currently in scope.
    Wildcard,
    /// Projects an explicit list of expressions.
    Items(Vec<ReturnItem>),
}

impl ReturnClause {
    /// Returns explicit projection items, or `None` for a wildcard projection.
    pub fn items(&self) -> Option<&[ReturnItem]> {
        match &self.projection {
            ReturnProjection::Wildcard => None,
            ReturnProjection::Items(items) => Some(items),
        }
    }
}

/// Represents an item in a RETURN clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnItem {
    /// Returned expression.
    pub expression: Expression,
    /// Optional alias.
    pub alias: Option<String>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents DISTINCT/ALL modifiers for projection and set contexts in GQL.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DistinctQualifier {
    /// No qualifier.
    None,
    /// DISTINCT qualifier.
    Distinct,
    /// ALL qualifier.
    All,
}

/// Represents an ORDER BY clause in GQL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderClause {
    /// Ordered sort specifications.
    pub items: Vec<OrderItem>,
    /// Source range covered by this AST node.
    pub span: Span,
}

impl OrderClause {
    pub(crate) fn transaction_intent(&self) -> TransactionIntent {
        TransactionIntent::combine(self.items.iter().map(|item| item.expression.transaction_intent()))
    }
}

/// Represents an individual order item in an ORDER BY clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderItem {
    /// Sort key expression.
    pub expression: Expression,
    /// Sort direction.
    pub direction: OrderDirection,
    /// Optional NULLS FIRST/LAST directive.
    pub nulls_ordering: Option<NullsOrdering>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents the direction of ordering in an ORDER BY clause.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum OrderDirection {
    /// ASC order.
    Ascending,
    /// DESC order.
    Descending,
}

/// Represents the nulls ordering in an ORDER BY clause.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum NullsOrdering {
    /// NULLS FIRST.
    First,
    /// NULLS LAST.
    Last,
}

/// Represents a GROUP BY clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupClause {
    /// Optional grouping keys.
    pub keys: Option<Vec<GroupKey>>,
    /// True when grouping set is explicitly empty.
    pub is_empty_grouping_set: bool,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a grouping key in a GROUP BY clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GroupKey {
    /// Grouping by binding variable.
    BindingVariable {
        /// Name of the binding variable used as the grouping key.
        name: String,
        /// Source range covered by this AST node.
        span: Span,
    },
}

/// Represents a LIMIT/OFFSET clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitClause {
    /// Optional LIMIT value.
    pub count: Option<PageValue>,
    /// Optional OFFSET value.
    pub offset: Option<PageValue>,
    /// Source range covered by this AST node.
    pub span: Span,
}

/// Represents a page value in a LIMIT/OFFSET clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PageValue {
    /// Numeric literal page value.
    Number {
        /// Non-negative numeric value used for pagination.
        value: usize,
        /// Source range covered by this AST node.
        span: Span,
    },
    /// Dynamic parameter page value.
    Parameter {
        /// Name of the dynamic parameter supplying the page value.
        name: String,
        /// Source range covered by this AST node.
        span: Span,
    },
}
