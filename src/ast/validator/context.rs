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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SymbolKind {
    Node,
    Edge,
    Path,
    Graph,
    BindingTable,
    Value,
    Unknown,
}

impl SymbolKind {
    fn from_type(data_type: &TypeSpec) -> Self {
        match data_type {
            TypeSpec::Node { .. } => Self::Node,
            TypeSpec::Edge { .. } => Self::Edge,
            TypeSpec::Path => Self::Path,
            TypeSpec::Graph { .. } => Self::Graph,
            TypeSpec::BindingTable { .. } => Self::BindingTable,
            TypeSpec::Any => Self::Unknown,
            TypeSpec::Union { members } => {
                let mut kinds = members.iter().map(Self::from_type);
                let first = kinds.next().unwrap_or(Self::Unknown);
                if kinds.all(|kind| kind == first) {
                    first
                } else {
                    Self::Unknown
                }
            }
            _ => Self::Value,
        }
    }

    fn pattern_type(self) -> TypeSpec {
        match self {
            Self::Node => TypeSpec::Node { node_type: None },
            Self::Edge => TypeSpec::Edge { edge_type: None },
            Self::Path => TypeSpec::Path,
            _ => TypeSpec::Any,
        }
    }
}

#[derive(Clone)]
pub(super) struct Symbol {
    pub kind: SymbolKind,
    pub data_type: Option<TypeSpec>,
    pub nullable: Option<bool>,
    pub span: Span,
}

impl Symbol {
    pub fn new(data_type: Option<TypeSpec>, nullable: Option<bool>, span: &Span) -> Self {
        let data_type = data_type.filter(|data_type| *data_type != TypeSpec::Any);
        let kind = data_type.as_ref().map_or(SymbolKind::Unknown, SymbolKind::from_type);
        Self {
            kind,
            data_type,
            nullable,
            span: span.clone(),
        }
    }

    pub fn declared(value_type: &ValueType, span: &Span) -> Self {
        Self::new(Some(value_type.base.clone()), Some(!value_type.not_null), span)
    }

    pub fn pattern(kind: SymbolKind, nullable: bool, grouped: bool, span: &Span) -> Self {
        let element_type = kind.pattern_type();
        let data_type = if grouped {
            TypeSpec::list_of(element_type)
        } else {
            element_type
        };
        Self {
            kind,
            data_type: Some(data_type),
            nullable: Some(nullable),
            span: span.clone(),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct SemanticContext {
    symbols: HashMap<String, Symbol>,
    order: Vec<String>,
    // Keep indexes for the existing expression and builtin validators.
    names: HashSet<String>,
    types: HashMap<String, TypeSpec>,
}

impl SemanticContext {
    #[cfg(test)]
    pub fn from_expression_scope(names: &HashSet<String>, types: &HashMap<String, TypeSpec>) -> Self {
        let mut context = Self::default();
        for name in names.iter().chain(types.keys()) {
            context.bind(name, Symbol::new(types.get(name).cloned(), None, &Span::default()));
        }
        context
    }

    pub fn names(&self) -> &HashSet<String> {
        &self.names
    }

    pub fn types(&self) -> &HashMap<String, TypeSpec> {
        &self.types
    }

    pub fn get(&self, name: &str) -> Option<&Symbol> {
        self.symbols.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Symbol)> {
        self.order.iter().map(|name| (name.as_str(), &self.symbols[name]))
    }

    pub fn bind(&mut self, name: &str, symbol: Symbol) {
        if self.names.insert(name.to_owned()) {
            self.order.push(name.to_owned());
        }
        if let Some(data_type) = &symbol.data_type {
            self.types.insert(name.to_owned(), data_type.clone());
        } else {
            self.types.remove(name);
        }
        self.symbols.insert(name.to_owned(), symbol);
    }

    pub fn bind_pattern(&mut self, name: &str, symbol: Symbol) -> Result<(), GqlError> {
        if let Some(previous) = self.get(name) {
            if previous.kind == symbol.kind
                && matches!(previous.data_type, Some(TypeSpec::List { .. }))
                    == matches!(symbol.data_type, Some(TypeSpec::List { .. }))
            {
                return Ok(());
            }
            if previous.kind != SymbolKind::Unknown {
                return Err(validation_err(
                    format!("Conflicting declaration of pattern variable '{name}'"),
                    Some(&symbol.span),
                ));
            }
        }
        self.bind(name, symbol);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.symbols.remove(name);
        self.order.retain(|entry| entry != name);
        self.names.remove(name);
        self.types.remove(name);
    }

    pub fn import(&mut self, other: &Self) {
        for (name, symbol) in other.iter() {
            self.bind(name, symbol.clone());
        }
    }

    pub fn expression_symbol(&self, expression: &Expression, span: &Span) -> Symbol {
        if let Expression::Variable { name, .. } = expression
            && let Some(symbol) = self.get(name.trim())
        {
            return Symbol {
                span: span.clone(),
                ..symbol.clone()
            };
        }
        let nullable = match expression {
            Expression::Literal(Literal::Null) => Some(true),
            Expression::Literal(Literal::Parameter(_)) => None,
            Expression::Literal(_) => Some(false),
            Expression::Cast(cast) if cast.target_type.not_null => Some(false),
            _ => None,
        };
        Symbol::new(self.infer(expression), nullable, span)
    }

    pub fn validate(&self, expression: &Expression) -> Result<(), GqlError> {
        validate_scoped_expression(expression, self)
    }

    pub fn infer(&self, expression: &Expression) -> Option<TypeSpec> {
        infer_expression_type(expression, self.types(), Some(self.names()))
    }
}

pub(super) struct QueryOutput {
    pub bindings: SemanticContext,
    pub columns: Option<Vec<OutputColumn>>,
    pub names_complete: bool,
    pub replaces_scope: bool,
}

pub(super) struct OutputColumn {
    pub names: Vec<String>,
    pub symbol: Symbol,
    pub explicit_alias: bool,
}

impl QueryOutput {
    pub fn projected(columns: Vec<OutputColumn>) -> Self {
        let mut bindings = SemanticContext::default();
        let mut names_complete = true;
        for column in &columns {
            names_complete &= !column.names.is_empty();
            for name in &column.names {
                bindings.bind(name, column.symbol.clone());
            }
        }
        Self {
            bindings,
            columns: Some(columns),
            names_complete,
            replaces_scope: true,
        }
    }

    pub fn empty() -> Self {
        Self {
            bindings: SemanticContext::default(),
            columns: None,
            names_complete: true,
            replaces_scope: false,
        }
    }

    pub fn finished() -> Self {
        Self {
            replaces_scope: true,
            ..Self::empty()
        }
    }

    pub fn unknown() -> Self {
        Self {
            names_complete: false,
            ..Self::empty()
        }
    }
}
