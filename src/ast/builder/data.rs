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
    /// Builds one ordered pipeline for the ambient or focused data-access body.
    pub(super) fn build_data_access_pipeline(cst: &LinearDataModifyingStatementContextAll) -> GqlResult<Statement> {
        let (clauses, result, span) = if let Some(ambient) = cst.ambientLinearDataModifyingStatement() {
            let body = Self::required(
                ambient.ambientLinearDataModifyingStatementBody(),
                "ambient data-access body",
            )?;
            (
                body.simpleLinearDataAccessingStatement(),
                body.primitiveResultStatement(),
                Self::extract_span(&*body),
            )
        } else if let Some(focused) = cst.focusedLinearDataModifyingStatement() {
            let body = Self::required(
                focused.focusedLinearDataModifyingStatementBody(),
                "focused data-access body",
            )?;
            (
                body.simpleLinearDataAccessingStatement(),
                body.primitiveResultStatement(),
                Self::extract_span(&*body),
            )
        } else {
            return Self::parse_error("Expected ambient or focused data-access statement");
        };

        let clauses = Self::required(clauses, "linear data-access clauses")?;
        let mut pipeline = Vec::new();
        for clause in clauses.simpleDataAccessingStatement_all() {
            if let Some(read) = clause.simpleQueryStatement() {
                Self::append_simple_query_clauses(&read, &mut pipeline)?;
            } else if let Some(write) = clause.simpleDataModifyingStatement() {
                pipeline.push(Self::build_mutation_clause(&write)?);
            } else {
                return Self::parse_error(format!("Unsupported data-access clause: {}", clause.get_text()));
            }
        }

        let result_statement = result
            .as_deref()
            .map(Self::build_result_statement_from_primitive_result_statement)
            .transpose()?;
        let statement = Statement::Query(Query::Basic(QueryClauses {
            pipeline,
            result_statement,
            span,
        }));
        Self::wrap_focused_linear_data_statement(cst, statement)
    }

    fn build_mutation_clause(cst: &SimpleDataModifyingStatementContextAll) -> GqlResult<QueryClause> {
        if let Some(call) = cst.callDataModifyingProcedureStatement() {
            let procedure = Self::required(call.callProcedureStatement(), "data-modifying CALL")?;
            return Self::build_call_clause_from_context(&procedure).map(QueryClause::DataModifyingCall);
        }

        let primitive = Self::required(cst.primitiveDataModifyingStatement(), "primitive data-modifying clause")?;
        let span = Self::extract_span(&*primitive);
        if let Some(insert) = primitive.insertStatement() {
            Self::build_insert_statement_from_context(&insert).map(QueryClause::Insert)
        } else if let Some(set) = primitive.setStatement() {
            Ok(QueryClause::Set(SetStatement {
                items: Self::build_set_items_from_context(&set)?,
                span,
            }))
        } else if let Some(remove) = primitive.removeStatement() {
            Ok(QueryClause::Remove(RemoveStatement {
                remove_clause: Self::build_remove_items_from_context(&remove)?,
                span,
            }))
        } else if let Some(delete) = primitive.deleteStatement() {
            let mode = if delete.DETACH().is_some() {
                DeleteMode::Detach
            } else if delete.NODETACH().is_some() {
                DeleteMode::NoDetach
            } else {
                DeleteMode::Unspecified
            };
            let items = Self::required(delete.deleteItemList(), "DELETE items")?;
            let delete_clause = DeleteClause {
                expressions: Self::build_expressions_from_delete_item_list(&items)?,
                mode,
                span: span.clone(),
            };
            Ok(QueryClause::Delete(DeleteStatement { delete_clause, span }))
        } else {
            Self::parse_error(format!("Unsupported mutation clause: {}", primitive.get_text()))
        }
    }

    /// Function to build an InsertStatement from an InsertStatementContext, extracting the graph pattern and constructing the corresponding AST nodes for the INSERT operation. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for an INSERT statement, such as the graph pattern and the list of path patterns to be inserted. --- IGNORE ---
    pub(super) fn build_insert_statement_from_context(cst: &InsertStatementContextAll) -> GqlResult<InsertStatement> {
        let span = Self::extract_span(cst);

        let graph = cst
            .insertGraphPattern()
            .ok_or_else(|| Self::parse_err("Expected insertGraphPattern".to_string()))?;

        let list = graph
            .insertPathPatternList()
            .ok_or_else(|| Self::parse_err("Expected insertPathPatternList".to_string()))?;

        let patterns = list
            .insertPathPattern_all()
            .into_iter()
            .map(|p| Self::build_insert_path_pattern_from_context(&p))
            .collect::<GqlResult<Vec<_>>>()?;

        Ok(InsertStatement { patterns, span })
    }

    /// Function to build a PathPattern from an InsertPathPatternContext, extracting the sequence of node and edge patterns that define the path to be inserted, and constructing the corresponding AST nodes for the path pattern. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for an INSERT path pattern, such as at least one node and a consistent sequence of nodes and edges. --- IGNORE ---
    pub(super) fn build_insert_path_pattern_from_context(cst: &InsertPathPatternContextAll) -> GqlResult<PathPattern> {
        let span = Self::extract_span(cst);

        let nodes = cst.insertNodePattern_all();
        if nodes.is_empty() {
            return Self::parse_error("INSERT path must contain at least one node");
        }

        let edges = cst.insertEdgePattern_all();
        if edges.len() + 1 != nodes.len() {
            return Self::parse_error("INSERT path has inconsistent node/edge sequence");
        }

        let mut elements = Vec::with_capacity(nodes.len() + edges.len());

        elements.push(PatternElement::Node(Self::build_insert_node_from_context(&nodes[0])?));

        for i in 0..edges.len() {
            elements.push(PatternElement::Edge(Self::build_insert_edge_from_context(&edges[i])?));
            elements.push(PatternElement::Node(Self::build_insert_node_from_context(
                &nodes[i + 1],
            )?));
        }

        Ok(PathPattern {
            variable: None,
            path_mode: None,
            path_search: None,
            alternation: None,
            elements,
            span: span.clone(),
        })
    }

    /// Function to build a Node from an InsertNodePatternContext, extracting the variable name, labels, and properties for the node to be inserted, and constructing the corresponding AST node for the node pattern. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for an INSERT node pattern, such as a valid variable declaration and properly specified labels and properties. --- IGNORE ---
    pub(super) fn build_insert_node_from_context(cst: &InsertNodePatternContextAll) -> GqlResult<Node> {
        let span = Self::extract_span(cst);

        let filler = cst.insertElementPatternFiller();

        let id = filler
            .as_ref()
            .and_then(|f| f.elementVariableDeclaration())
            .map(|v| Self::identifier_text(&v.get_text()));

        let labels = filler
            .as_ref()
            .and_then(|f| f.labelAndPropertySetSpecification())
            .and_then(|s| s.labelSetSpecification())
            .map(|ls| Self::build_insert_labels_expression(&ls))
            .transpose()?;

        let properties = filler
            .as_ref()
            .and_then(|f| f.labelAndPropertySetSpecification())
            .and_then(|s| s.elementPropertySpecification())
            .map(|p| Self::build_property_map_from_context(&p))
            .transpose()?;

        Ok(Node {
            id,
            labels,
            properties,
            where_clause: None,
            span: span.clone(),
        })
    }

    /// Function to build an Edge from an InsertEdgePatternContext, extracting the variable name, labels, properties, and direction for the edge to be inserted, and constructing the corresponding AST node for the edge pattern. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for an INSERT edge pattern, such as a valid variable declaration and properly specified labels and properties. --- IGNORE ---
    pub(super) fn build_insert_edge_from_context(cst: &InsertEdgePatternContextAll) -> GqlResult<Edge> {
        let span = Self::extract_span(cst);

        let direction = if cst.insertEdgePointingLeft().is_some() {
            EdgeDirection::Incoming
        } else if cst.insertEdgePointingRight().is_some() {
            EdgeDirection::Outgoing
        } else {
            EdgeDirection::Undirected
        };

        let filler = if let Some(x) = cst.insertEdgePointingLeft() {
            x.insertElementPatternFiller()
        } else if let Some(x) = cst.insertEdgePointingRight() {
            x.insertElementPatternFiller()
        } else if let Some(x) = cst.insertEdgeUndirected() {
            x.insertElementPatternFiller()
        } else {
            None
        };

        let id = filler
            .as_ref()
            .and_then(|f| f.elementVariableDeclaration())
            .map(|v| Self::identifier_text(&v.get_text()));

        let labels = filler
            .as_ref()
            .and_then(|f| f.labelAndPropertySetSpecification())
            .and_then(|s| s.labelSetSpecification())
            .map(|ls| Self::build_insert_labels_expression(&ls))
            .transpose()?;

        let properties = filler
            .as_ref()
            .and_then(|f| f.labelAndPropertySetSpecification())
            .and_then(|s| s.elementPropertySpecification())
            .map(|p| Self::build_property_map_from_context(&p))
            .transpose()?;

        Ok(Edge {
            id,
            labels,
            properties,
            where_clause: None,
            direction,
            quantifier: None,
            span: span.clone(),
        })
    }

    /// Function to build an Expression representing a set of labels from a LabelSetSpecificationContext, extracting the label names and constructing a logical expression that represents the presence of those labels. This function also includes error handling to ensure that the CST structure is valid and contains at least one label, as well as constructing the appropriate AST nodes for the label expression. --- IGNORE ---
    pub(super) fn build_insert_labels_expression(cst: &LabelSetSpecificationContextAll) -> GqlResult<Expression> {
        let span = Self::extract_span(cst);

        let labels = cst.labelName_all();
        if labels.is_empty() {
            return Self::parse_error("Empty labelSetSpecification in INSERT");
        }

        let mut expr = Expression::Literal(Literal::String(Self::identifier_text(&labels[0].get_text())));
        for label in labels.into_iter().skip(1) {
            expr = Expression::Binary(BinaryExpression {
                left: Box::new(expr),
                operator: Operator::And,
                right: Box::new(Expression::Literal(Literal::String(Self::identifier_text(
                    &label.get_text(),
                )))),
                span: span.clone(),
            });
        }

        Ok(expr)
    }

    /// Function to build a list of SetItem from a SetStatementContext, handling different types of SET items (property setting, label setting, variable setting) and extracting the relevant components from the CST to construct the corresponding AST nodes for each type of SET item. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for each type of SET item. --- IGNORE ---
    pub(super) fn build_set_items_from_context(cst: &SetStatementContextAll) -> GqlResult<Vec<SetItem>> {
        let set_item_list = cst
            .setItemList()
            .ok_or_else(|| Self::parse_err("Expected setItemList".to_string()))?;
        let items = set_item_list.setItem_all();
        items
            .iter()
            .map(|item| Self::build_set_item_from_context(item))
            .collect()
    }

    /// Function to build a SetItem from a SetItemContext, handling property setting, label setting, and variable setting, and extracting the relevant components from the CST. --- IGNORE ---
    pub(super) fn build_set_item_from_context(cst: &SetItemContextAll) -> GqlResult<SetItem> {
        let span = Self::extract_span(cst);

        if let Some(prop) = cst.setPropertyItem() {
            let binding = prop
                .bindingVariableReference()
                .ok_or_else(|| Self::parse_err("Expected bindingVariableReference".to_string()))?
                .get_text();
            let binding = Self::identifier_text(&binding);
            let prop_name = prop
                .propertyName()
                .ok_or_else(|| Self::parse_err("Expected propertyName".to_string()))?
                .get_text();
            let prop_name = Self::identifier_text(&prop_name);
            let value_expr = prop
                .valueExpression()
                .ok_or_else(|| Self::parse_err("Expected valueExpression".to_string()))?;
            let value = Self::build_expression_from_context(&value_expr)?;
            Ok(SetItem::Property {
                property: PropertyAccess {
                    object: binding,
                    property: prop_name,
                    span: span.clone(),
                },
                value,
                span: span.clone(),
            })
        } else if let Some(label_item) = cst.setLabelItem() {
            let variable = label_item
                .bindingVariableReference()
                .ok_or_else(|| Self::parse_err("Expected bindingVariableReference".to_string()))?
                .get_text();
            let variable = Self::identifier_text(&variable);
            let label_name = label_item
                .labelName()
                .ok_or_else(|| Self::parse_err("Expected labelName".to_string()))?
                .get_text();
            let label_name = Self::identifier_text(&label_name);
            let labels = Expression::Literal(Literal::String(label_name));
            Ok(SetItem::Label {
                variable,
                labels,
                span: span.clone(),
            })
        } else if let Some(all_prop) = cst.setAllPropertiesItem() {
            let variable = all_prop
                .bindingVariableReference()
                .ok_or_else(|| Self::parse_err("Expected bindingVariableReference".to_string()))?
                .get_text();
            let variable = Self::identifier_text(&variable);
            let property_list = all_prop.propertyKeyValuePairList();
            let properties = if let Some(list) = property_list {
                Self::build_property_key_value_pair_list(&list)?
            } else {
                Vec::new()
            };
            let value = Expression::Map(properties);
            Ok(SetItem::Variable {
                variable,
                value,
                span: span.clone(),
            })
        } else {
            Self::parse_error(format!("CST not valid: unsupported SET item: {}", cst.get_text()))
        }
    }

    /// Function to build a list of RemoveItem from a RemoveStatementContext, handling different types of REMOVE items (property removal, label removal, variable removal) and extracting the relevant components from the CST to construct the corresponding AST nodes for each type of REMOVE item. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for each type of REMOVE item. --- IGNORE ---
    pub(super) fn build_remove_items_from_context(cst: &RemoveStatementContextAll) -> GqlResult<Vec<RemoveItem>> {
        let remove_item_list = cst
            .removeItemList()
            .ok_or_else(|| Self::parse_err("Expected removeItemList".to_string()))?;
        let items = remove_item_list.removeItem_all();
        items
            .iter()
            .map(|item| Self::build_remove_item_from_context(item))
            .collect()
    }

    /// Function to build a RemoveItem from a RemoveItemContext, handling property removal, label removal, and variable removal, and extracting the relevant components from the CST. --- IGNORE ---
    pub(super) fn build_remove_item_from_context(cst: &RemoveItemContextAll) -> GqlResult<RemoveItem> {
        let span = Self::extract_span(cst);

        if let Some(prop) = cst.removePropertyItem() {
            let binding = prop
                .bindingVariableReference()
                .ok_or_else(|| Self::parse_err("Expected bindingVariableReference".to_string()))?
                .get_text();
            let binding = Self::identifier_text(&binding);
            let prop_name = prop
                .propertyName()
                .ok_or_else(|| Self::parse_err("Expected propertyName".to_string()))?
                .get_text();
            let prop_name = Self::identifier_text(&prop_name);
            Ok(RemoveItem::Property {
                property: PropertyAccess {
                    object: binding,
                    property: prop_name,
                    span: span.clone(),
                },
                span: span.clone(),
            })
        } else if let Some(label_item) = cst.removeLabelItem() {
            let variable = label_item
                .bindingVariableReference()
                .ok_or_else(|| Self::parse_err("Expected bindingVariableReference".to_string()))?
                .get_text();
            let variable = Self::identifier_text(&variable);
            let label_name = label_item
                .labelName()
                .ok_or_else(|| Self::parse_err("Expected labelName".to_string()))?
                .get_text();
            let label_name = Self::identifier_text(&label_name);
            let labels = Expression::Literal(Literal::String(label_name));
            Ok(RemoveItem::Label {
                variable,
                labels,
                span: span.clone(),
            })
        } else {
            Self::parse_error(format!("CST not valid: unsupported REMOVE item: {}", cst.get_text()))
        }
    }

    /// Function to build a list of Expressions from a DeleteItemListContext, extracting the value expressions for each delete item in the CST and constructing the corresponding AST nodes for the delete clause. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for each delete item, such as a value expression. --- IGNORE ---
    pub(super) fn build_expressions_from_delete_item_list(cst: &DeleteItemListContextAll) -> GqlResult<Vec<Expression>> {
        let delete_items = cst.deleteItem_all();
        delete_items
            .iter()
            .map(|item| {
                let value_expr = item
                    .valueExpression()
                    .ok_or_else(|| Self::parse_err("Expected valueExpression in deleteItem".to_string()))?;
                Self::build_expression_from_context(&value_expr)
            })
            .collect()
    }

    /// Function to build a list of PropertyItem from a PropertyKeyValuePairListContext, extracting the key-value pairs for properties and constructing the corresponding AST nodes for the property map. This function also includes error handling to ensure that the CST structure is valid and contains the expected elements for each property key-value pair, such as a property name and a value expression. --- IGNORE ---
    pub(super) fn build_property_key_value_pair_list(
        cst: &PropertyKeyValuePairListContextAll,
    ) -> GqlResult<Vec<PropertyItem>> {
        let span = Self::extract_span(cst);

        let pairs = cst.propertyKeyValuePair_all();
        pairs
            .iter()
            .map(|pair| {
                let key = pair
                    .propertyName()
                    .ok_or_else(|| Self::parse_err("Expected propertyName".to_string()))?
                    .get_text();
                let key = Self::identifier_text(&key);
                let value_expr = pair
                    .valueExpression()
                    .ok_or_else(|| Self::parse_err("Expected valueExpression".to_string()))?;
                let value = Self::build_expression_from_context(&value_expr)?;
                Ok(PropertyItem {
                    key,
                    value,
                    span: span.clone(),
                })
            })
            .collect()
    }
}
