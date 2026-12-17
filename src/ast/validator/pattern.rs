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

pub(super) fn validate_match_clause(clause: &MatchClause, scope: &mut SemanticContext) -> Result<(), GqlError> {
    match clause {
        MatchClause::Required { pattern, .. } => validate_graph_match(pattern, scope),
        MatchClause::Optional { matches, span } => {
            if matches.is_empty() {
                return Err(validation_err("OPTIONAL block cannot be empty", Some(span)));
            }

            let mut local = scope.clone();
            for matched in matches {
                validate_match_clause(matched, &mut local)?;
            }

            for (name, symbol) in local.iter() {
                if scope.get(name).is_none() {
                    scope.bind(
                        name,
                        Symbol {
                            nullable: Some(true),
                            ..symbol.clone()
                        },
                    );
                }
            }
            Ok(())
        }
    }
}

fn validate_graph_match(graph: &MatchClauseItem, scope: &mut SemanticContext) -> Result<(), GqlError> {
    if graph.patterns.is_empty() {
        return Err(validation_err("Graph pattern cannot be empty", Some(&graph.span)));
    }

    let paths = graph
        .patterns
        .iter()
        .map(|path| collect_path_bindings(path, None))
        .collect::<Result<Vec<_>, _>>()?;
    let mut bindings = PatternBindings::default();
    for path in &paths {
        bindings.extend(path)?;
    }

    let pattern_scope = bindings.scope(scope)?;
    let mut local_scope = pattern_scope.clone();
    for binding in &bindings.ordered {
        if binding.kind == Some(SymbolKind::Path) {
            local_scope.remove(binding.name);
        }
    }
    for (index, path) in graph.patterns.iter().enumerate() {
        let external = outside_operand(&local_scope, scope, &paths, index);
        validate_match_path(path, &external, match_path_prefix(path, graph)?, false)?;
    }

    if let Some(predicate) = &graph.where_clause {
        validate_pattern_predicate(predicate, &pattern_scope, "WHERE/FILTER")?;
    }

    if let Some(items) = &graph.yield_items {
        if items.is_empty() {
            return Err(validation_err("Graph pattern YIELD cannot be empty", Some(&graph.span)));
        }
        let mut yielded = HashSet::new();
        for item in items {
            let name = item.variable.trim();
            match bindings.get(name) {
                Some(binding) if binding.kind.is_none() => {
                    return Err(validation_err(
                        format!("Cannot YIELD subpath marker '{name}'"),
                        Some(&item.span),
                    ));
                }
                None => {
                    return Err(validation_err(
                        format!("Unknown graph pattern YIELD variable '{name}'"),
                        Some(&item.span),
                    ));
                }
                Some(_) => {}
            }
            if !yielded.insert(name.to_owned()) {
                return Err(validation_err(
                    format!("Duplicate graph pattern YIELD variable '{name}'"),
                    Some(&item.span),
                ));
            }
        }
        for item in items {
            let name = item.variable.trim();
            if let Some(symbol) = pattern_scope.get(name) {
                scope.bind(name, symbol.clone());
            }
        }
    } else {
        for binding in bindings.ordered {
            if binding.kind.is_some()
                && let Some(symbol) = pattern_scope.get(binding.name)
            {
                scope.bind(binding.name, symbol.clone());
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct PatternBindings<'a> {
    by_name: HashMap<&'a str, usize>,
    ordered: Vec<PatternBinding<'a>>,
}

#[derive(Clone, Copy)]
struct PatternBinding<'a> {
    name: &'a str,
    // A subpath marker has no value binding.
    kind: Option<SymbolKind>,
    grouped: bool,
    conditional: bool,
    span: &'a Span,
}

impl<'a> PatternBindings<'a> {
    fn get(&self, name: &str) -> Option<&PatternBinding<'a>> {
        self.by_name.get(name).map(|&index| &self.ordered[index])
    }

    fn insert(&mut self, binding: PatternBinding<'a>, alternative: bool) -> Result<(), GqlError> {
        let PatternBinding {
            name,
            kind,
            grouped,
            conditional,
            span,
        } = binding;
        if name.is_empty() {
            return Err(validation_err("Pattern variable cannot be empty", Some(span)));
        }
        if let Some(&index) = self.by_name.get(name) {
            let existing = &mut self.ordered[index];
            let element = matches!(kind, Some(SymbolKind::Node | SymbolKind::Edge));
            if existing.kind != kind
                || existing.grouped != grouped
                || (!alternative && (!element || grouped || conditional || existing.conditional))
            {
                return Err(validation_err(
                    format!(
                        "Conflicting declaration of pattern variable '{name}' (first declaration at {}:{})",
                        existing.span.start_line, existing.span.start_col
                    ),
                    Some(span),
                ));
            }
            existing.conditional |= conditional;
        } else {
            self.by_name.insert(name, self.ordered.len());
            self.ordered.push(binding);
        }
        Ok(())
    }

    fn extend(&mut self, other: &Self) -> Result<(), GqlError> {
        for binding in &other.ordered {
            self.insert(*binding, false)?;
        }
        Ok(())
    }

    fn scope(&self, outer: &SemanticContext) -> Result<SemanticContext, GqlError> {
        let mut scope = outer.clone();
        for binding in &self.ordered {
            if let Some(kind) = binding.kind {
                scope.bind_pattern(
                    binding.name,
                    Symbol::pattern(kind, binding.conditional, binding.grouped, binding.span),
                )?;
            }
        }
        Ok(scope)
    }
}

fn pattern_binding<'a>(name: &'a str, kind: Option<SymbolKind>, span: &'a Span) -> PatternBinding<'a> {
    PatternBinding {
        name: name.trim(),
        kind,
        grouped: false,
        conditional: false,
        span,
    }
}

fn collect_path_bindings<'a>(
    path: &'a PathPattern,
    subpath_span: Option<&'a Span>,
) -> Result<PatternBindings<'a>, GqlError> {
    let terms = path_pattern_term_slices(path);
    let mut bindings = PatternBindings::default();
    let mut occurrences = HashMap::new();
    for term in &terms {
        let mut branch = PatternBindings::default();
        for element in *term {
            branch.extend(&collect_element_bindings(element)?)?;
        }
        for binding in branch.ordered {
            *occurrences.entry(binding.name).or_insert(0) += 1;
            bindings.insert(binding, true)?;
        }
    }
    for binding in &mut bindings.ordered {
        binding.conditional |= occurrences[binding.name] < terms.len();
    }
    if let Some(name) = &path.variable {
        let kind = subpath_span.is_none().then_some(SymbolKind::Path);
        bindings.insert(pattern_binding(name, kind, subpath_span.unwrap_or(&path.span)), false)?;
    }
    Ok(bindings)
}

fn collect_element_bindings(element: &PatternElement) -> Result<PatternBindings<'_>, GqlError> {
    let mut bindings = PatternBindings::default();
    let declaration = match element {
        PatternElement::Node(node) => node.id.as_ref().map(|name| (name, SymbolKind::Node, &node.span, None)),
        PatternElement::Edge(edge) => edge
            .id
            .as_ref()
            .map(|name| (name, SymbolKind::Edge, &edge.span, edge.quantifier.as_ref())),
        PatternElement::Group(group) => return collect_path_bindings(&group.pattern, Some(&group.span)),
        PatternElement::Quantified(path) => {
            bindings = collect_element_bindings(&path.operand)?;
            apply_quantifier(&mut bindings, &path.quantifier);
            return Ok(bindings);
        }
        PatternElement::Simplified(_) => None,
    };
    if let Some((name, kind, span, quantifier)) = declaration {
        bindings.insert(pattern_binding(name, Some(kind), span), false)?;
        if let Some(quantifier) = quantifier {
            apply_quantifier(&mut bindings, quantifier);
        }
    }
    Ok(bindings)
}

fn apply_quantifier(bindings: &mut PatternBindings<'_>, quantifier: &PathQuantifier) {
    for binding in &mut bindings.ordered {
        binding.grouped |= *quantifier != PathQuantifier::Optional;
        binding.conditional |= *quantifier == PathQuantifier::Optional;
    }
}

// Drop the operand's exports before entering its local scope. Retain any
// binding supplied independently by a concatenated sibling or an outer scope.
fn outside_operand(
    scope: &SemanticContext,
    outer: &SemanticContext,
    siblings: &[PatternBindings<'_>],
    index: usize,
) -> SemanticContext {
    let mut external = scope.clone();
    for binding in &siblings[index].ordered {
        let element = matches!(binding.kind, Some(SymbolKind::Node | SymbolKind::Edge));
        if element
            && !siblings
                .iter()
                .enumerate()
                .any(|(other, bindings)| other != index && bindings.get(binding.name).is_some())
        {
            if let Some(previous) = outer.get(binding.name) {
                external.bind(binding.name, previous.clone());
            } else {
                external.remove(binding.name);
            }
        }
    }
    external
}

#[derive(Clone, Copy)]
struct PathConstraints<'a> {
    mode: Option<&'a PathMode>,
    search: Option<&'a PathSearch>,
}

fn match_path_prefix<'a>(path: &'a PathPattern, graph: &'a MatchClauseItem) -> Result<PathConstraints<'a>, GqlError> {
    let mut mode = path.path_mode.as_ref();
    let mut search = path.path_search.as_ref();
    if let Some(keep) = &graph.keep {
        if let Some(local) = search {
            return Err(validation_err(
                format!("KEEP cannot be combined with a path search prefix ({local:?})"),
                Some(&keep.span),
            ));
        }
        if let (Some(local), Some(global)) = (mode, keep.path_mode.as_ref())
            && local != global
        {
            return Err(validation_err(
                format!("KEEP path mode {global:?} conflicts with path mode {local:?}"),
                Some(&keep.span),
            ));
        }
        mode = mode.or(keep.path_mode.as_ref());
        search = keep.path_search.as_ref();
    }

    // The implementation-defined default preserves unprefixed open repetitions.
    let match_mode = graph.match_mode.unwrap_or(GraphMatchMode::DifferentEdges);
    if match_mode == GraphMatchMode::DifferentEdges && matches!(mode, None | Some(PathMode::Walk)) {
        mode = Some(&PathMode::Trail);
    }
    Ok(PathConstraints { mode, search })
}

fn validate_match_path(
    path: &PathPattern,
    outer: &SemanticContext,
    constraints: PathConstraints<'_>,
    in_repetition: bool,
) -> Result<(), GqlError> {
    let local = path.path_mode.as_ref();
    // Any restrictive mode bounds repetitions. Node restrictions also let us
    // diagnose cycles forced by the pattern.
    let mode = [local, constraints.mode]
        .into_iter()
        .flatten()
        .max_by_key(|mode| match mode {
            PathMode::Walk => 0,
            PathMode::Trail => 1,
            PathMode::Simple => 2,
            PathMode::Acyclic => 3,
        });
    let constraints = PathConstraints { mode, ..constraints };
    validate_path_cycles(path, mode)?;

    let terms = path_pattern_term_slices(path);
    if terms.is_empty() || terms.iter().any(|term| term.is_empty()) {
        return Err(validation_err("Path pattern cannot be empty", Some(&path.span)));
    }
    for term in terms {
        let siblings = term
            .iter()
            .map(collect_element_bindings)
            .collect::<Result<Vec<_>, _>>()?;
        let mut bindings = PatternBindings::default();
        for sibling in &siblings {
            bindings.extend(sibling)?;
        }
        let mut term_scope = bindings.scope(outer)?;
        for (index, element) in term.iter().enumerate() {
            match element {
                PatternElement::Node(node) => validate_node(node, &mut term_scope)?,
                PatternElement::Edge(edge) if edge.quantifier.is_none() => validate_edge(edge, &mut term_scope)?,
                _ => {
                    let external = outside_operand(&term_scope, outer, &siblings, index);
                    validate_match_element(element, &external, constraints, in_repetition)?;
                }
            }
        }
    }
    Ok(())
}

fn validate_match_element(
    element: &PatternElement,
    outer: &SemanticContext,
    constraints: PathConstraints<'_>,
    in_repetition: bool,
) -> Result<(), GqlError> {
    match element {
        PatternElement::Node(node) => validate_node(node, &mut outer.clone()),
        PatternElement::Edge(edge) => {
            if let Some(quantifier) = &edge.quantifier {
                validate_match_quantifier(quantifier, &edge.span, constraints, in_repetition)?;
            }
            validate_edge(edge, &mut outer.clone())
        }
        PatternElement::Group(group) => {
            validate_match_path(&group.pattern, outer, constraints, in_repetition)?;
            if let Some(predicate) = &group.where_clause {
                let scope = collect_path_bindings(&group.pattern, Some(&group.span))?.scope(outer)?;
                validate_pattern_predicate(predicate, &scope, "Subpath WHERE clause")?;
            }
            Ok(())
        }
        PatternElement::Quantified(path) => {
            validate_match_quantifier(&path.quantifier, &path.span, constraints, in_repetition)?;
            if path.quantifier != PathQuantifier::Optional && !has_required_edge(&path.operand) {
                return Err(validation_err(
                    "A repeated path operand must contain an edge in every alternative",
                    Some(&path.span),
                ));
            }
            validate_match_element(
                &path.operand,
                outer,
                constraints,
                in_repetition || path.quantifier != PathQuantifier::Optional,
            )
        }
        PatternElement::Simplified(path) => validate_simplified_path(&path.expression, constraints, in_repetition),
    }
}

fn validate_simplified_path(
    expression: &SimplifiedPathExpression,
    constraints: PathConstraints<'_>,
    in_repetition: bool,
) -> Result<(), GqlError> {
    use SimplifiedPathExpression::*;
    match expression {
        Edge { .. } => {}
        Group { expression, .. }
        | Negated {
            operand: expression, ..
        }
        | DirectionOverride {
            operand: expression, ..
        } => {
            validate_simplified_path(expression, constraints, in_repetition)?;
        }
        Quantified {
            operand,
            quantifier,
            span,
        } => {
            validate_match_quantifier(quantifier, span, constraints, in_repetition)?;
            if *quantifier != PathQuantifier::Optional && !simplified_has_required_edge(operand) {
                return Err(validation_err(
                    "A repeated path operand must contain an edge in every alternative",
                    Some(span),
                ));
            }
            validate_simplified_path(
                operand,
                constraints,
                in_repetition || *quantifier != PathQuantifier::Optional,
            )?;
        }
        Concatenation { operands, .. } | Alternation { operands, .. } => {
            for operand in operands {
                validate_simplified_path(operand, constraints, in_repetition)?;
            }
        }
        Conjunction { left, right, .. } => {
            validate_simplified_path(left, constraints, in_repetition)?;
            validate_simplified_path(right, constraints, in_repetition)?;
        }
    }
    Ok(())
}

fn validate_pattern_predicate(predicate: &WhereClause, scope: &SemanticContext, name: &str) -> Result<(), GqlError> {
    validate_condition(&predicate.condition, scope, name, &predicate.span)?;
    check_no_aggregates_in_where(&predicate.condition)
}

/// Helper function to extract slices of pattern elements for each alternative in a path pattern, or a single slice if there is no alternation. This allows validation logic to uniformly process each linear sequence of pattern elements regardless of whether the original pattern was defined with alternatives or not.
pub(super) fn path_pattern_term_slices(pattern: &PathPattern) -> Vec<&[PatternElement]> {
    if let Some(alternation) = &pattern.alternation {
        return alternation
            .alternatives
            .iter()
            .map(|elements| elements.as_slice())
            .collect();
    }

    vec![pattern.elements.as_slice()]
}

pub(super) fn validate_path_mode_cycle_constraints(pattern: &PathPattern) -> Result<(), GqlError> {
    validate_path_cycles(pattern, pattern.path_mode.as_ref())
}

fn validate_path_cycles(pattern: &PathPattern, mode: Option<&PathMode>) -> Result<(), GqlError> {
    let Some(mode @ (PathMode::Simple | PathMode::Acyclic)) = mode else {
        return Ok(());
    };

    for term in path_pattern_term_slices(pattern) {
        let last_position = term.iter().filter(|element| has_required_edge(element)).count();
        let mut position = 0;
        let mut seen = HashMap::new();
        for element in term {
            position += usize::from(has_required_edge(element));
            let PatternElement::Node(node) = element else { continue };
            let Some(name) = node.id.as_deref().map(str::trim).filter(|name| !name.is_empty()) else {
                continue;
            };
            let first = *seen.entry(name).or_insert(position);
            let closes_simple_path = *mode == PathMode::Simple && first == 0 && position == last_position;
            if first < position && !closes_simple_path {
                return Err(validation_err(
                    format!("Path mode {mode:?} forbids repeating node '{name}' at distinct path positions"),
                    Some(&node.span),
                ));
            }
        }
    }
    Ok(())
}

fn has_required_edge(element: &PatternElement) -> bool {
    match element {
        PatternElement::Node(_) => false,
        PatternElement::Edge(edge) => edge.quantifier.as_ref().is_none_or(requires_repetition),
        PatternElement::Group(group) => path_pattern_term_slices(&group.pattern)
            .into_iter()
            .all(|term| term.iter().any(has_required_edge)),
        PatternElement::Quantified(path) => requires_repetition(&path.quantifier) && has_required_edge(&path.operand),
        PatternElement::Simplified(path) => simplified_has_required_edge(&path.expression),
    }
}

fn simplified_has_required_edge(expression: &SimplifiedPathExpression) -> bool {
    use SimplifiedPathExpression::*;
    match expression {
        Edge { .. } | Negated { .. } => true,
        Group {
            expression: operand, ..
        }
        | DirectionOverride { operand, .. } => simplified_has_required_edge(operand),
        Quantified {
            operand, quantifier, ..
        } => requires_repetition(quantifier) && simplified_has_required_edge(operand),
        Concatenation { operands, .. } => operands.iter().any(simplified_has_required_edge),
        Alternation { operands, .. } => operands.iter().all(simplified_has_required_edge),
        Conjunction { left, right, .. } => simplified_has_required_edge(left) || simplified_has_required_edge(right),
    }
}

fn requires_repetition(quantifier: &PathQuantifier) -> bool {
    matches!(
        quantifier,
        PathQuantifier::Exact(1..) | PathQuantifier::AtLeast(1..) | PathQuantifier::Range { min: 1.., .. }
    )
}

/// Function to validate node pattern content and register node variables into scope.
pub(super) fn validate_node(node: &Node, scope: &mut SemanticContext) -> Result<(), GqlError> {
    if let Some(id) = &node.id {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err(validation_err(
                "Node variable cannot be empty".to_string(),
                Some(&node.span.clone()),
            ));
        } else {
            scope.bind_pattern(trimmed, Symbol::pattern(SymbolKind::Node, false, false, &node.span))?;
        }
    }

    if let Some(labels) = &node.labels {
        scope.validate(labels)?;
    }

    if let Some(properties) = &node.properties {
        validate_property_map(properties, scope)?;
    }

    if let Some(where_clause) = &node.where_clause {
        validate_condition(where_clause, scope, "Node WHERE clause", &node.span)?;
        check_no_aggregates_in_where(where_clause)?;
    }
    Ok(())
}
/// Validates edge predicates with the edge variable bound to a single edge.
pub(super) fn validate_edge(edge: &Edge, scope: &mut SemanticContext) -> Result<(), GqlError> {
    if let Some(id) = &edge.id {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err(validation_err(
                "Edge variable cannot be empty".to_string(),
                Some(&edge.span.clone()),
            ));
        } else {
            scope.bind_pattern(trimmed, Symbol::pattern(SymbolKind::Edge, false, false, &edge.span))?;
        }
    }

    if let Some(labels) = &edge.labels {
        scope.validate(labels)?;
    }

    if let Some(properties) = &edge.properties {
        validate_property_map(properties, scope)?;
    }

    if let Some(where_clause) = &edge.where_clause {
        validate_condition(where_clause, scope, "Edge WHERE clause", &edge.span)?;
        check_no_aggregates_in_where(where_clause)?;
    }
    Ok(())
}

fn validate_path_quantifier(quantifier: &PathQuantifier, span: &Span) -> Result<(), GqlError> {
    if let PathQuantifier::Range { min, max } = quantifier
        && min > max
    {
        return Err(validation_err(
            format!("Invalid path quantifier range: lower bound {min} is greater than upper bound {max}"),
            Some(span),
        ));
    }
    Ok(())
}

fn validate_match_quantifier(
    quantifier: &PathQuantifier,
    span: &Span,
    constraints: PathConstraints<'_>,
    in_repetition: bool,
) -> Result<(), GqlError> {
    validate_path_quantifier(quantifier, span)?;
    if in_repetition && *quantifier != PathQuantifier::Optional {
        return Err(validation_err(
            "A repeated path operand cannot contain another repetition",
            Some(span),
        ));
    }

    let unbounded = matches!(quantifier, PathQuantifier::AtLeast(_));
    if unbounded
        && matches!(constraints.mode, None | Some(PathMode::Walk))
        && matches!(constraints.search, None | Some(PathSearch::All))
    {
        return Err(validation_err(
            "An unbounded REPEATABLE ELEMENTS path needs a restrictive path mode or search",
            Some(span),
        ));
    }
    Ok(())
}

/// Function to validate key/value pairs of a property map expression.
pub(super) fn validate_property_map(property_map: &PropertyMap, scope: &SemanticContext) -> Result<(), GqlError> {
    for prop in &property_map.properties {
        if prop.key.trim().is_empty() {
            return Err(validation_err(
                "Property key cannot be empty".to_string(),
                Some(&prop.span.clone()),
            ));
        }
        scope.validate(&prop.value)?;
    }
    Ok(())
}
