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

impl GQLAstBuilder {
    /// Builds one pipeline match, preserving each optional operand as a unit.
    pub(super) fn build_match_statement(statement: &MatchStatementContextAll) -> GqlResult<MatchClause> {
        if let Some(simple) = statement.simpleMatchStatement() {
            return Self::build_simple_match(&simple);
        }

        let operand = statement
            .optionalMatchStatement()
            .and_then(|optional_match| optional_match.optionalOperand())
            .ok_or_else(|| Self::parse_err("CST not valid: optionalOperand missing in OPTIONAL MATCH".into()))?;

        let matches = if let Some(simple) = operand.simpleMatchStatement() {
            vec![Self::build_simple_match(&simple)?]
        } else if let Some(block) = operand.matchStatementBlock() {
            let statements = block.matchStatement_all();
            if statements.is_empty() {
                return Self::parse_error("CST not valid: empty matchStatementBlock in OPTIONAL MATCH");
            }
            statements
                .iter()
                .map(|statement| Self::build_match_statement(statement))
                .collect::<GqlResult<Vec<_>>>()?
        } else {
            return Self::parse_error("CST not valid: unsupported OPTIONAL operand");
        };
        Ok(MatchClause::Optional {
            matches,
            span: Self::extract_span(statement),
        })
    }

    fn build_simple_match(statement: &SimpleMatchStatementContextAll) -> GqlResult<MatchClause> {
        let table = Self::required(
            statement.graphPatternBindingTable(),
            "MATCH graph pattern binding table",
        )?;
        let pattern = Self::required(table.graphPattern(), "MATCH graph pattern")?;
        let yields = table
            .graphPatternYieldClause()
            .map(|clause| {
                let items = Self::required(clause.graphPatternYieldItemList(), "graph pattern YIELD list")?;
                items
                    .graphPatternYieldItem_all()
                    .iter()
                    .map(|item| {
                        let variable = Self::required(item.bindingVariableReference(), "graph pattern YIELD variable")?;
                        Ok(GraphPatternYieldItem {
                            variable: Self::identifier_text(&variable.get_text()),
                            span: Self::extract_span(&**item),
                        })
                    })
                    .collect::<GqlResult<Vec<_>>>()
            })
            .transpose()?;
        let pattern = Self::build_graph_match_item(&pattern, yields, Self::extract_span(&*table))?;
        Ok(MatchClause::Required {
            pattern,
            span: Self::extract_span(statement),
        })
    }

    pub(super) fn build_graph_match_item(
        pattern: &GraphPatternContextAll,
        yield_items: Option<Vec<GraphPatternYieldItem>>,
        span: Span,
    ) -> GqlResult<MatchClauseItem> {
        let paths = Self::required(pattern.pathPatternList(), "graph pattern path list")?;
        let patterns = paths
            .pathPattern_all()
            .iter()
            .map(|path| Self::build_path_pattern_from_context(path))
            .collect::<GqlResult<Vec<_>>>()?;
        let match_mode = pattern
            .matchMode()
            .map(|mode| {
                if mode.repeatableElementsMatchMode().is_some() {
                    Ok(GraphMatchMode::RepeatableElements)
                } else if mode.differentEdgesMatchMode().is_some() {
                    Ok(GraphMatchMode::DifferentEdges)
                } else {
                    Self::parse_error("Unsupported graph match mode")
                }
            })
            .transpose()?;
        let keep = pattern
            .keepClause()
            .map(|keep| {
                let prefix = Self::required(keep.pathPatternPrefix(), "KEEP path prefix")?;
                let (path_mode, path_search) = Self::build_path_prefix(&prefix)?;
                Ok(KeepClause {
                    path_mode,
                    path_search,
                    span: Self::extract_span(&*keep),
                })
            })
            .transpose()?;
        let where_clause = pattern
            .graphPatternWhereClause()
            .as_deref()
            .map(Self::build_where_clause_from_context)
            .transpose()?;

        Ok(MatchClauseItem {
            patterns,
            match_mode,
            keep,
            where_clause,
            yield_items,
            span,
        })
    }

    pub(super) fn build_path_pattern_from_context(path: &PathPatternContextAll) -> GqlResult<PathPattern> {
        let expression = Self::required(path.pathPatternExpression(), "path pattern expression")?;
        let (path_mode, path_search) = path
            .pathPatternPrefix()
            .as_deref()
            .map(Self::build_path_prefix)
            .transpose()?
            .unwrap_or_default();
        let mut pattern = Self::build_path_expression(&expression)?;
        pattern.variable = path
            .pathVariableDeclaration()
            .and_then(|declaration| declaration.pathVariable())
            .map(|variable| Self::identifier_text(&variable.get_text()));
        pattern.path_mode = path_mode;
        pattern.path_search = path_search;
        pattern.span = Self::extract_span(path);
        Ok(pattern)
    }

    fn build_path_expression(expression: &PathPatternExpressionContextAll) -> GqlResult<PathPattern> {
        let span = Self::extract_span(expression);
        let mut alternatives = Self::extract_path_terms_from_expression(expression)?
            .iter()
            .map(|term| {
                term.pathFactor_all()
                    .iter()
                    .map(|factor| Self::build_element_from_factor(factor))
                    .collect()
            })
            .collect::<GqlResult<Vec<Vec<PatternElement>>>>()?;

        let (elements, alternation) = match Self::path_expression_flavor(expression) {
            PathExpressionFlavor::Single => {
                let elements = alternatives
                    .pop()
                    .ok_or_else(|| Self::parse_err("Missing path term".into()))?;
                (elements, None)
            }
            flavor => {
                let operator = if flavor == PathExpressionFlavor::Union {
                    PathAlternationOperator::Union
                } else {
                    PathAlternationOperator::MultisetAlternation
                };
                (
                    Vec::new(),
                    Some(PathAlternation {
                        operator,
                        alternatives,
                        span: span.clone(),
                    }),
                )
            }
        };

        Ok(PathPattern {
            variable: None,
            path_mode: None,
            path_search: None,
            alternation,
            elements,
            span,
        })
    }

    fn build_path_prefix(prefix: &PathPatternPrefixContextAll) -> GqlResult<(Option<PathMode>, Option<PathSearch>)> {
        if let Some(mode) = prefix.pathModePrefix().and_then(|prefix| prefix.pathMode()) {
            return Ok((Some(Self::build_path_mode(&mode)), None));
        }
        let search = Self::required(prefix.pathSearchPrefix(), "path search prefix")?;
        let mode = Self::extract_path_mode_from_search_prefix(&search);
        Ok((mode, Self::build_path_search_from_prefix(&search)?))
    }

    fn build_path_mode(mode: &PathModeContextAll) -> PathMode {
        if mode.WALK().is_some() {
            PathMode::Walk
        } else if mode.TRAIL().is_some() {
            PathMode::Trail
        } else if mode.SIMPLE().is_some() {
            PathMode::Simple
        } else {
            PathMode::Acyclic
        }
    }

    fn extract_path_mode_from_search_prefix(prefix: &PathSearchPrefixContextAll) -> Option<PathMode> {
        let mode = if let Some(all) = prefix.allPathSearch() {
            all.pathMode()
        } else if let Some(any) = prefix.anyPathSearch() {
            any.pathMode()
        } else {
            let shortest = prefix.shortestPathSearch()?;
            shortest
                .allShortestPathSearch()
                .and_then(|search| search.pathMode())
                .or_else(|| shortest.anyShortestPathSearch().and_then(|search| search.pathMode()))
                .or_else(|| {
                    shortest
                        .countedShortestPathSearch()
                        .and_then(|search| search.pathMode())
                })
                .or_else(|| {
                    shortest
                        .countedShortestGroupSearch()
                        .and_then(|search| search.pathMode())
                })
        };
        mode.as_deref().map(Self::build_path_mode)
    }

    fn build_path_search_from_prefix(prefix: &PathSearchPrefixContextAll) -> GqlResult<Option<PathSearch>> {
        let search = if prefix.allPathSearch().is_some() {
            PathSearch::All
        } else if let Some(any) = prefix.anyPathSearch() {
            match any.numberOfPaths() {
                Some(count) => PathSearch::CountedAnyPaths {
                    count: Self::build_path_count(count.nonNegativeIntegerSpecification())?,
                },
                None => PathSearch::Any,
            }
        } else {
            let shortest = Self::required(prefix.shortestPathSearch(), "shortest path search")?;
            if shortest.allShortestPathSearch().is_some() {
                PathSearch::AllShortest
            } else if shortest.anyShortestPathSearch().is_some() {
                PathSearch::AnyShortest
            } else if let Some(counted) = shortest.countedShortestPathSearch() {
                let paths = Self::required(counted.numberOfPaths(), "shortest path count")?;
                PathSearch::CountedShortestPaths {
                    count: Some(Self::build_path_count(paths.nonNegativeIntegerSpecification())?),
                }
            } else if let Some(grouped) = shortest.countedShortestGroupSearch() {
                let groups = grouped
                    .numberOfGroups()
                    .map(|groups| Self::build_path_count(groups.nonNegativeIntegerSpecification()))
                    .transpose()?;
                PathSearch::CountedShortestGroups { groups }
            } else {
                return Self::parse_error("Unsupported shortest path search");
            }
        };
        Ok(Some(search))
    }

    fn build_path_count(count: Option<Rc<NonNegativeIntegerSpecificationContextAll>>) -> GqlResult<PathCount> {
        let count = Self::required(count, "path search count")?;
        if let Some(integer) = count.unsignedInteger() {
            integer
                .get_text()
                .parse()
                .map(PathCount::Literal)
                .map_err(|_| Self::parse_err("Path search count is out of range".into()))
        } else if let Some(parameter) = count.dynamicParameterSpecification() {
            Ok(PathCount::Parameter(parameter.get_text()))
        } else {
            Self::parse_error("Unsupported path search count")
        }
    }

    /// Function to extract a pathTerm from a PathPatternContext, with validation that it is present and unique
    pub(super) fn build_quantifier_from_context(ctx: &GraphPatternQuantifierContextAll) -> GqlResult<PathQuantifier> {
        if ctx.ASTERISK().is_some() {
            return Ok(PathQuantifier::AtLeast(0));
        }
        if ctx.PLUS_SIGN().is_some() {
            return Ok(PathQuantifier::AtLeast(1));
        }
        if let Some(fixed) = ctx.fixedQuantifier() {
            let n = fixed
                .unsignedInteger()
                .ok_or_else(|| Self::parse_err("fixedQuantifier missing unsignedInteger".into()))?
                .get_text()
                .parse::<u32>()
                .map_err(|_| Self::parse_err("Invalid fixed quantifier".into()))?;
            return Ok(PathQuantifier::Exact(n));
        }
        if let Some(general) = ctx.generalQuantifier() {
            let min = general
                .lowerBound()
                .and_then(|l| l.unsignedInteger())
                .map(|i| i.get_text().parse::<u32>())
                .transpose()
                .map_err(|_| Self::parse_err("Invalid lower bound in quantifier".into()))?
                .unwrap_or(0);

            let max = general
                .upperBound()
                .and_then(|u| u.unsignedInteger())
                .map(|i| i.get_text().parse::<u32>())
                .transpose()
                .map_err(|_| Self::parse_err("Invalid upper bound in quantifier".into()))?;

            return Ok(match (min, max) {
                (0, Some(m)) => PathQuantifier::AtMost(m),
                (m, None) => PathQuantifier::AtLeast(m),
                (m, Some(n)) => PathQuantifier::Range { min: m, max: n },
            });
        }

        Self::parse_error("Unrecognized graphPatternQuantifier")
    }

    fn build_element_from_primary(primary: &PathPrimaryContextAll) -> GqlResult<PatternElement> {
        match primary {
            PathPrimaryContextAll::PpElementPatternContext(ctx) => {
                let element = Self::required(ctx.elementPattern(), "path element")?;
                if let Some(node) = element.nodePattern() {
                    Ok(PatternElement::Node(Self::build_node_from_context(&node)?))
                } else if let Some(edge) = element.edgePattern() {
                    Ok(PatternElement::Edge(Self::build_edge_from_context(&edge)?))
                } else {
                    Self::parse_error("Expected a node or edge pattern")
                }
            }
            PathPrimaryContextAll::PpParenthesizedPathPatternExpressionContext(ctx) => {
                let group = Self::required(ctx.parenthesizedPathPatternExpression(), "parenthesized path")?;
                let expression = Self::required(group.pathPatternExpression(), "subpath expression")?;
                let mut pattern = Self::build_path_expression(&expression)?;
                pattern.variable = group
                    .subpathVariableDeclaration()
                    .and_then(|declaration| declaration.subpathVariable())
                    .map(|variable| Self::identifier_text(&variable.get_text()));
                pattern.path_mode = group
                    .pathModePrefix()
                    .and_then(|prefix| prefix.pathMode())
                    .as_deref()
                    .map(Self::build_path_mode);
                let where_clause = group
                    .parenthesizedPathPatternWhereClause()
                    .map(|clause| {
                        let condition = Self::required(
                            clause
                                .searchCondition()
                                .and_then(|expr| expr.booleanValueExpression())
                                .and_then(|expr| expr.valueExpression()),
                            "subpath WHERE condition",
                        )?;
                        Ok(WhereClause {
                            condition: Self::build_expression_from_context(&condition)?,
                            span: Self::extract_span(&*clause),
                        })
                    })
                    .transpose()?;
                Ok(PatternElement::Group(PathGroup {
                    pattern,
                    where_clause,
                    span: Self::extract_span(&*group),
                }))
            }
            PathPrimaryContextAll::PpSimplifiedPathPatternExpressionContext(ctx) => {
                let simplified = Self::required(ctx.simplifiedPathPatternExpression(), "simplified path")?;
                Self::build_simplified_path(&simplified).map(PatternElement::Simplified)
            }
            _ => Self::parse_error("Unsupported path primary"),
        }
    }

    fn build_simplified_path(simplified: &SimplifiedPathPatternExpressionContextAll) -> GqlResult<SimplifiedPath> {
        use EdgeDirection::*;
        let (direction, contents) = if let Some(x) = simplified.simplifiedDefaultingLeft() {
            (Incoming, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingUndirected() {
            (Undirected, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingRight() {
            (Outgoing, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingLeftOrUndirected() {
            (IncomingOrUndirected, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingUndirectedOrRight() {
            (UndirectedOrOutgoing, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingLeftOrRight() {
            (Both, x.simplifiedContents())
        } else if let Some(x) = simplified.simplifiedDefaultingAnyDirection() {
            (Any, x.simplifiedContents())
        } else {
            return Self::parse_error("Unknown simplified path direction");
        };
        let contents = Self::required(contents, "simplified path contents")?;
        Ok(SimplifiedPath {
            default_direction: direction,
            expression: Self::build_simplified_contents(&contents)?,
            span: Self::extract_span(simplified),
        })
    }

    fn build_simplified_contents(contents: &SimplifiedContentsContextAll) -> GqlResult<SimplifiedPathExpression> {
        if let Some(term) = contents.simplifiedTerm() {
            return Self::build_simplified_term(&term);
        }

        let (operator, terms) = if let Some(union) = contents.simplifiedPathUnion() {
            (PathAlternationOperator::Union, union.simplifiedTerm_all())
        } else if let Some(alternation) = contents.simplifiedMultisetAlternation() {
            (
                PathAlternationOperator::MultisetAlternation,
                alternation.simplifiedTerm_all(),
            )
        } else {
            return Self::parse_error("Unsupported simplified path contents");
        };
        let operands = terms
            .iter()
            .map(|term| Self::build_simplified_term(term))
            .collect::<GqlResult<Vec<_>>>()?;
        Ok(SimplifiedPathExpression::Alternation {
            operator,
            operands,
            span: Self::extract_span(contents),
        })
    }

    fn build_simplified_term(term: &SimplifiedTermContextAll) -> GqlResult<SimplifiedPathExpression> {
        let mut terms = Vec::new();
        Self::collect_simplified_terms(term, &mut terms)?;
        let mut sequence = terms
            .iter()
            .map(|term| Self::build_simplified_low(term))
            .collect::<GqlResult<Vec<_>>>()?;
        Ok(if sequence.len() == 1 {
            sequence.remove(0)
        } else {
            SimplifiedPathExpression::Concatenation {
                operands: sequence,
                span: Self::extract_span(term),
            }
        })
    }

    fn collect_simplified_terms<'input>(
        term: &SimplifiedTermContextAll<'input>,
        terms: &mut Vec<Rc<SimplifiedFactorLowContextAll<'input>>>,
    ) -> GqlResult<()> {
        let factor = match term {
            SimplifiedTermContextAll::SimplifiedConcatenationLabelContext(concat) => {
                let left = Self::required(concat.simplifiedTerm(), "left simplified term")?;
                Self::collect_simplified_terms(&left, terms)?;
                concat.simplifiedFactorLow()
            }
            SimplifiedTermContextAll::SimplifiedFactorLowLabelContext(base) => base.simplifiedFactorLow(),
            _ => return Self::parse_error("Unsupported simplified path term"),
        };
        terms.push(Self::required(factor, "simplified term operand")?);
        Ok(())
    }

    fn build_simplified_low(factor: &SimplifiedFactorLowContextAll) -> GqlResult<SimplifiedPathExpression> {
        match factor {
            SimplifiedFactorLowContextAll::SimplifiedFactorHighLabelContext(ctx) => {
                let high = Self::required(ctx.simplifiedFactorHigh(), "simplified path factor")?;
                Self::build_simplified_high(&high)
            }
            SimplifiedFactorLowContextAll::SimplifiedConjunctionLabelContext(ctx) => {
                let left = Self::required(ctx.simplifiedFactorLow(), "left simplified conjunction operand")?;
                let right = Self::required(ctx.simplifiedFactorHigh(), "right simplified conjunction operand")?;
                Ok(SimplifiedPathExpression::Conjunction {
                    left: Box::new(Self::build_simplified_low(&left)?),
                    right: Box::new(Self::build_simplified_high(&right)?),
                    span: Self::extract_span(factor),
                })
            }
            _ => Self::parse_error("Unsupported simplified path factor"),
        }
    }

    fn build_simplified_high(factor: &SimplifiedFactorHighContextAll) -> GqlResult<SimplifiedPathExpression> {
        let (tertiary, quantifier) = if let Some(tertiary) = factor.simplifiedTertiary() {
            (tertiary, None)
        } else if let Some(quantified) = factor.simplifiedQuantified() {
            let context = Self::required(quantified.graphPatternQuantifier(), "simplified path quantifier")?;
            (
                Self::required(quantified.simplifiedTertiary(), "quantified simplified path")?,
                Some(Self::build_quantifier_from_context(&context)?),
            )
        } else if let Some(questioned) = factor.simplifiedQuestioned() {
            (
                Self::required(questioned.simplifiedTertiary(), "optional simplified path")?,
                Some(PathQuantifier::Optional),
            )
        } else {
            return Self::parse_error("Unsupported simplified path quantifier");
        };
        let expression = if let Some(override_ctx) = tertiary.simplifiedDirectionOverride() {
            let (secondary, direction) = Self::build_simplified_override(&override_ctx)?;
            SimplifiedPathExpression::DirectionOverride {
                direction,
                operand: Box::new(Self::build_simplified_secondary(&secondary)?),
                span: Self::extract_span(&*override_ctx),
            }
        } else {
            let secondary = Self::required(tertiary.simplifiedSecondary(), "simplified path secondary")?;
            Self::build_simplified_secondary(&secondary)?
        };
        Ok(match quantifier {
            Some(quantifier) => SimplifiedPathExpression::Quantified {
                operand: Box::new(expression),
                quantifier,
                span: Self::extract_span(factor),
            },
            None => expression,
        })
    }

    fn build_simplified_secondary(secondary: &SimplifiedSecondaryContextAll) -> GqlResult<SimplifiedPathExpression> {
        let span = Self::extract_span(secondary);
        let (primary, negated) = if let Some(primary) = secondary.simplifiedPrimary() {
            (primary, false)
        } else {
            let negation = Self::required(secondary.simplifiedNegation(), "simplified path negation")?;
            (
                Self::required(negation.simplifiedPrimary(), "negated simplified path")?,
                true,
            )
        };
        let expression = if let Some(label) = primary.labelName() {
            SimplifiedPathExpression::Edge {
                label: Self::identifier_text(&label.get_text()),
                span: Self::extract_span(&*primary),
            }
        } else {
            let contents = Self::required(primary.simplifiedContents(), "simplified path group contents")?;
            SimplifiedPathExpression::Group {
                expression: Box::new(Self::build_simplified_contents(&contents)?),
                span: Self::extract_span(&*primary),
            }
        };
        Ok(if negated {
            SimplifiedPathExpression::Negated {
                operand: Box::new(expression),
                span,
            }
        } else {
            expression
        })
    }

    fn build_simplified_override<'input>(
        context: &SimplifiedDirectionOverrideContextAll<'input>,
    ) -> GqlResult<(Rc<SimplifiedSecondaryContextAll<'input>>, EdgeDirection)> {
        use EdgeDirection::*;
        let (secondary, direction) = if let Some(x) = context.simplifiedOverrideLeft() {
            (x.simplifiedSecondary(), Incoming)
        } else if let Some(x) = context.simplifiedOverrideUndirected() {
            (x.simplifiedSecondary(), Undirected)
        } else if let Some(x) = context.simplifiedOverrideRight() {
            (x.simplifiedSecondary(), Outgoing)
        } else if let Some(x) = context.simplifiedOverrideLeftOrUndirected() {
            (x.simplifiedSecondary(), IncomingOrUndirected)
        } else if let Some(x) = context.simplifiedOverrideUndirectedOrRight() {
            (x.simplifiedSecondary(), UndirectedOrOutgoing)
        } else if let Some(x) = context.simplifiedOverrideLeftOrRight() {
            (x.simplifiedSecondary(), Both)
        } else if let Some(x) = context.simplifiedOverrideAnyDirection() {
            (x.simplifiedSecondary(), Any)
        } else {
            return Self::parse_error("Unknown simplified path direction override");
        };
        Ok((
            Self::required(secondary, "simplified path direction operand")?,
            direction,
        ))
    }

    pub(super) fn path_expression_flavor<'input>(
        path_expression: &PathPatternExpressionContextAll<'input>,
    ) -> PathExpressionFlavor {
        match path_expression {
            PathPatternExpressionContextAll::PpePathTermContext(_) => PathExpressionFlavor::Single,
            PathPatternExpressionContextAll::PpePatternUnionContext(_) => PathExpressionFlavor::Union,
            PathPatternExpressionContextAll::PpeMultisetAlternationContext(_) => PathExpressionFlavor::MultisetAlternation,
            _ => PathExpressionFlavor::Single,
        }
    }

    pub(super) fn extract_path_terms_from_expression<'input>(
        path_expression: &PathPatternExpressionContextAll<'input>,
    ) -> GqlResult<Vec<Rc<PathTermContextAll<'input>>>> {
        match path_expression {
            PathPatternExpressionContextAll::PpePathTermContext(context) => context
                .pathTerm()
                .map(|t| vec![t])
                .ok_or_else(|| Self::parse_err("CST not valid: pathTerm missing in pathPatternExpression".into())),
            PathPatternExpressionContextAll::PpePatternUnionContext(context) => Ok(context.pathTerm_all()),
            PathPatternExpressionContextAll::PpeMultisetAlternationContext(context) => Ok(context.pathTerm_all()),
            _ => Ok(Vec::new()),
        }
    }

    fn build_element_from_factor(factor: &PathFactorContextAll) -> GqlResult<PatternElement> {
        let (primary, quantifier) = match factor {
            PathFactorContextAll::PfPathPrimaryContext(ctx) => (ctx.pathPrimary(), None),
            PathFactorContextAll::PfQuantifiedPathPrimaryContext(ctx) => {
                let quantifier = Self::required(ctx.graphPatternQuantifier(), "graph pattern quantifier")?;
                (
                    ctx.pathPrimary(),
                    Some(Self::build_quantifier_from_context(&quantifier)?),
                )
            }
            PathFactorContextAll::PfQuestionedPathPrimaryContext(ctx) => {
                (ctx.pathPrimary(), Some(PathQuantifier::Optional))
            }
            _ => return Self::parse_error("Unsupported path factor"),
        };
        let primary = Self::required(primary, "path factor operand")?;
        let operand = Self::build_element_from_primary(&primary)?;
        Ok(match (operand, quantifier) {
            (PatternElement::Edge(mut edge), Some(quantifier)) => {
                edge.quantifier = Some(quantifier);
                edge.span = Self::extract_span(factor);
                PatternElement::Edge(edge)
            }
            (operand, Some(quantifier)) => PatternElement::Quantified(QuantifiedPath {
                operand: Box::new(operand),
                quantifier,
                span: Self::extract_span(factor),
            }),
            (operand, None) => operand,
        })
    }

    pub(super) fn build_node_from_context(node_pattern: &NodePatternContextAll) -> GqlResult<Node> {
        let span = Self::extract_span(node_pattern);

        let filler = node_pattern
            .elementPatternFiller()
            .ok_or_else(|| Self::parse_err("CST not valid: elementPatternFiller missing in nodePattern".into()))?;

        let id = filler
            .elementVariableDeclaration()
            .and_then(|declaration| declaration.elementVariable())
            .map(|variable| Self::identifier_text(&variable.get_text()));

        let labels = filler
            .isLabelExpression()
            .and_then(|is_label_expr| is_label_expr.labelExpression())
            .map(|label_expr| Self::build_label_expression_from_context(&label_expr))
            .transpose()?;

        let properties = Self::build_properties_from_filler(&filler)?;

        let where_clause = filler
            .elementPatternPredicate()
            .and_then(|predicate| predicate.elementPatternWhereClause())
            .and_then(|where_ctx| where_ctx.searchCondition())
            .and_then(|search_cond| search_cond.booleanValueExpression())
            .and_then(|bool_expr| bool_expr.valueExpression())
            .map(|expr_ctx| Self::build_expression_from_context(&expr_ctx))
            .transpose()?
            .map(Box::new);

        Ok(Node {
            id,
            labels,
            properties,
            where_clause,
            span: span.clone(),
        })
    }

    /// Function to build an Edge from an EdgePatternContext
    pub(super) fn build_edge_from_context(edge_pattern: &EdgePatternContextAll) -> GqlResult<Edge> {
        let span = Self::extract_span(edge_pattern);

        let (direction, filler) = Self::build_edge_shape(edge_pattern)?;
        let (id, labels, properties, where_clause) = if let Some(filler) = filler {
            let id = filler
                .elementVariableDeclaration()
                .and_then(|declaration| declaration.elementVariable())
                .map(|variable| Self::identifier_text(&variable.get_text()));

            let labels = filler
                .isLabelExpression()
                .and_then(|is_label_expr| is_label_expr.labelExpression())
                .map(|label_expr| Self::build_label_expression_from_context(&label_expr))
                .transpose()?;

            let properties = Self::build_properties_from_filler(&filler)?;

            let where_clause = filler
                .elementPatternPredicate()
                .and_then(|predicate| predicate.elementPatternWhereClause())
                .and_then(|where_ctx| where_ctx.searchCondition())
                .and_then(|search_cond| search_cond.booleanValueExpression())
                .and_then(|bool_expr| bool_expr.valueExpression())
                .map(|expr_ctx| Self::build_expression_from_context(&expr_ctx))
                .transpose()?
                .map(Box::new);

            (id, labels, properties, where_clause)
        } else {
            (None, None, None, None)
        };

        Ok(Edge {
            id,
            labels,
            properties,
            direction,
            quantifier: None,
            where_clause,
            span: span.clone(),
        })
    }

    /// Helper function to build properties from a filler
    pub(super) fn build_properties_from_filler(filler: &ElementPatternFillerContextAll) -> GqlResult<Option<PropertyMap>> {
        filler
            .elementPatternPredicate()
            .and_then(|predicate| predicate.elementPropertySpecification())
            .map(|spec| Self::build_property_map_from_context(&spec))
            .transpose()
    }

    /// Function to build a property map from a context
    pub(super) fn build_property_map_from_context(spec: &ElementPropertySpecificationContextAll) -> GqlResult<PropertyMap> {
        let span = Self::extract_span(spec);

        let list = spec.propertyKeyValuePairList().ok_or_else(|| {
            Self::parse_err("CST not valid: propertyKeyValuePairList missing in elementPropertySpecification".into())
        })?;

        let properties = list
            .propertyKeyValuePair_all()
            .into_iter()
            .map(|pair| {
                let key = pair
                    .propertyName()
                    .map(|name| Self::identifier_text(&name.get_text()))
                    .ok_or_else(|| {
                        Self::parse_err("CST non valido: propertyName mancante in propertyKeyValuePair".into())
                    })?;

                let value_ctx = pair.valueExpression().ok_or_else(|| {
                    Self::parse_err("CST non valido: valueExpression mancante in propertyKeyValuePair".into())
                })?;

                let value = Self::build_expression_from_context(&value_ctx)?;
                Ok(PropertyItem {
                    key,
                    value,
                    span: span.clone(),
                })
            })
            .collect::<GqlResult<Vec<_>>>()?;

        Ok(PropertyMap {
            properties,
            span: span.clone(),
        })
    }

    fn build_edge_shape<'input>(
        pattern: &EdgePatternContextAll<'input>,
    ) -> GqlResult<(EdgeDirection, Option<Rc<ElementPatternFillerContextAll<'input>>>)> {
        use EdgeDirection::*;
        if let Some(full) = pattern.fullEdgePattern() {
            let (direction, filler) = if let Some(edge) = full.fullEdgePointingLeft() {
                (Incoming, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgeUndirected() {
                (Undirected, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgePointingRight() {
                (Outgoing, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgeLeftOrUndirected() {
                (IncomingOrUndirected, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgeUndirectedOrRight() {
                (UndirectedOrOutgoing, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgeLeftOrRight() {
                (Both, edge.elementPatternFiller())
            } else if let Some(edge) = full.fullEdgeAnyDirection() {
                (Any, edge.elementPatternFiller())
            } else {
                return Self::parse_error("Unsupported full edge pattern");
            };
            return Ok((direction, Some(Self::required(filler, "edge pattern filler")?)));
        }

        let edge = Self::required(pattern.abbreviatedEdgePattern(), "abbreviated edge pattern")?;
        let direction = if edge.LEFT_ARROW().is_some() {
            Incoming
        } else if edge.TILDE().is_some() {
            Undirected
        } else if edge.RIGHT_ARROW().is_some() {
            Outgoing
        } else if edge.LEFT_ARROW_TILDE().is_some() {
            IncomingOrUndirected
        } else if edge.TILDE_RIGHT_ARROW().is_some() {
            UndirectedOrOutgoing
        } else if edge.LEFT_MINUS_RIGHT().is_some() {
            Both
        } else if edge.MINUS_SIGN().is_some() {
            Any
        } else {
            return Self::parse_error("Unsupported abbreviated edge pattern");
        };
        Ok((direction, None))
    }

    /// Function to build a label expression from a LabelExpressionContext, handling different types of label expressions (name, wildcard, negation, conjunction, disjunction, parentheses) and extracting the relevant components from the CST.
    pub(super) fn build_label_expression_from_context(
        label_expression: &LabelExpressionContextAll,
    ) -> GqlResult<Expression> {
        let span = Self::extract_span(label_expression);

        match label_expression {
            LabelExpressionContextAll::LabelExpressionNameContext(ctx) => {
                let label = ctx
                    .labelName()
                    .map(|name| Self::identifier_text(&name.get_text()))
                    .ok_or_else(|| Self::parse_err("CST not valid: labelName missing".into()))?;
                Ok(Expression::Literal(Literal::String(label)))
            }
            LabelExpressionContextAll::LabelExpressionWildcardContext(_) => {
                Ok(Expression::Literal(Literal::String("%".to_string())))
            }
            LabelExpressionContextAll::LabelExpressionNegationContext(ctx) => {
                let inner = ctx
                    .labelExpression()
                    .ok_or_else(|| Self::parse_err("CST not valid: labelExpression missing in negation".into()))?;
                let expression = Self::build_label_expression_from_context(&inner)?;
                Ok(Expression::Unary(UnaryExpression {
                    operator: Operator::Not,
                    expression: Box::new(expression),
                    span: span.clone(),
                }))
            }
            LabelExpressionContextAll::LabelExpressionConjunctionContext(ctx) => {
                let left_ctx = ctx
                    .labelExpression(0)
                    .ok_or_else(|| Self::parse_err("CST not valid: left operand missing in conjunction".into()))?;
                let right_ctx = ctx
                    .labelExpression(1)
                    .ok_or_else(|| Self::parse_err("CST not valid: right operand missing in conjunction".into()))?;

                let left = Self::build_label_expression_from_context(&left_ctx)?;
                let right = Self::build_label_expression_from_context(&right_ctx)?;

                Ok(Expression::Binary(BinaryExpression {
                    left: Box::new(left),
                    operator: Operator::And,
                    right: Box::new(right),
                    span: span.clone(),
                }))
            }
            LabelExpressionContextAll::LabelExpressionDisjunctionContext(ctx) => {
                let left_ctx = ctx
                    .labelExpression(0)
                    .ok_or_else(|| Self::parse_err("CST not valid: left operand missing in disjunction".into()))?;
                let right_ctx = ctx
                    .labelExpression(1)
                    .ok_or_else(|| Self::parse_err("CST not valid: right operand missing in disjunction".into()))?;

                let left = Self::build_label_expression_from_context(&left_ctx)?;
                let right = Self::build_label_expression_from_context(&right_ctx)?;

                Ok(Expression::Binary(BinaryExpression {
                    left: Box::new(left),
                    operator: Operator::Or,
                    right: Box::new(right),
                    span: span.clone(),
                }))
            }
            LabelExpressionContextAll::LabelExpressionParenthesizedContext(ctx) => {
                let inner = ctx
                    .labelExpression()
                    .ok_or_else(|| Self::parse_err("CST not valid: labelExpression missing in parentheses".into()))?;
                Self::build_label_expression_from_context(&inner)
            }
            _ => Self::parse_error("Type of labelExpression not supported"),
        }
    }

    /// Function to build a WhereClause from a GraphPatternWhereClauseContext
    pub(super) fn build_where_clause_from_context(
        graph_pattern_where_clause: &GraphPatternWhereClauseContextAll,
    ) -> GqlResult<WhereClause> {
        let span = Self::extract_span(graph_pattern_where_clause);

        let condition = graph_pattern_where_clause
            .searchCondition()
            .ok_or_else(|| Self::parse_err("CST not valid: searchCondition missing in graphPatternWhereClause".into()))?
            .booleanValueExpression()
            .and_then(|expression| expression.valueExpression())
            .map(|expression| Self::build_expression_from_context(&expression))
            .ok_or_else(|| Self::parse_err("CST not valid: booleanValueExpression missing in searchCondition".into()))??;

        Ok(WhereClause {
            condition,
            span: span.clone(),
        })
    }

    /// Function to build a FilterClause from a FilterStatementContext
    pub(super) fn build_filter_clause_from_context(filter: &FilterStatementContextAll) -> GqlResult<FilterClause> {
        let span = Self::extract_span(filter);

        if let Some(where_clause) = filter.whereClause() {
            let condition = where_clause
                .searchCondition()
                .ok_or_else(|| Self::parse_err("CST not valid: searchCondition missing in whereClause".into()))?
                .booleanValueExpression()
                .and_then(|expression| expression.valueExpression())
                .map(|expression| Self::build_expression_from_context(&expression))
                .ok_or_else(|| Self::parse_err("CST not valid: booleanValueExpression missing in whereClause".into()))??;
            return Ok(FilterClause {
                condition,
                span: span.clone(),
            });
        }

        let condition = filter
            .searchCondition()
            .ok_or_else(|| Self::parse_err("CST not valid: searchCondition missing in filterStatement".into()))?
            .booleanValueExpression()
            .and_then(|expression| expression.valueExpression())
            .map(|expression| Self::build_expression_from_context(&expression))
            .ok_or_else(|| Self::parse_err("CST not valid: booleanValueExpression missing in searchCondition".into()))??;

        Ok(FilterClause {
            condition,
            span: span.clone(),
        })
    }

    /// Function to build a ForClause from a ForStatementContext, extracting the variable and expression components from the CST and constructing the corresponding AST node.
    pub(super) fn build_for_clause_from_context(for_stmt: &ForStatementContextAll) -> GqlResult<ForClause> {
        let span = Self::extract_span(for_stmt);

        let for_item: Rc<antlr4rust::parser_rule_context::BaseParserRuleContext<'_, ForItemContextExt<'_>>> = for_stmt
            .forItem()
            .ok_or_else(|| Self::parse_err("CST not valid: forItem missing in forStatement".into()))?;

        let variable = for_item
            .forItemAlias()
            .and_then(|a| a.bindingVariable())
            .map(|v| Self::identifier_text(&v.get_text()))
            .ok_or_else(|| Self::parse_err("CST not valid: bindingVariable missing in forItemAlias".into()))?;

        let expression = for_item
            .forItemSource()
            .and_then(|s| s.valueExpression())
            .map(|e| Self::build_expression_from_context(&e))
            .ok_or_else(|| Self::parse_err("CST not valid: valueExpression missing in forItemSource".into()))??;

        let ordinality_or_offset_variable = for_stmt
            .forOrdinalityOrOffset()
            .and_then(|ctx| ctx.bindingVariable())
            .map(|ctx| Self::identifier_text(&ctx.get_text()));

        Ok(ForClause {
            variable,
            expression,
            ordinality_or_offset_variable,
            span: span.clone(),
        })
    }
}
