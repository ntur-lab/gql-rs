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
    pub(super) fn build_nested_graph_type_specification(
        cst: &NestedGraphTypeSpecificationContextAll,
    ) -> GqlResult<NestedGraphTypeSpecification> {
        let list = Self::required(
            cst.graphTypeSpecificationBody().and_then(|body| body.elementTypeList()),
            "graph type element list",
        )?;
        let element_type_specifications = list
            .elementTypeSpecification_all()
            .iter()
            .map(|element| {
                if let Some(node) = element.nodeTypeSpecification() {
                    Self::build_catalog_node_type(&node).map(ElementTypeSpecification::Node)
                } else if let Some(edge) = element.edgeTypeSpecification() {
                    Self::build_catalog_edge_type(&edge).map(ElementTypeSpecification::Edge)
                } else {
                    Self::parse_error("Unsupported graph type element")
                }
            })
            .collect::<GqlResult<Vec<_>>>()?;
        Ok(NestedGraphTypeSpecification {
            element_type_specifications,
            span: Self::extract_span(cst),
        })
    }

    fn build_catalog_node_type(cst: &NodeTypeSpecificationContextAll) -> GqlResult<NodeTypeSpecification> {
        let (name, alias, filler) = if let Some(pattern) = cst.nodeTypePattern() {
            (
                pattern.nodeTypeName(),
                pattern.localNodeTypeAlias(),
                pattern.nodeTypeFiller(),
            )
        } else if let Some(phrase) = cst.nodeTypePhrase() {
            let body = Self::required(phrase.nodeTypePhraseFiller(), "node type phrase")?;
            (body.nodeTypeName(), phrase.localNodeTypeAlias(), body.nodeTypeFiller())
        } else {
            return Self::parse_error("Unsupported catalog node type");
        };

        Ok(NodeTypeSpecification {
            type_name: name.map(|name| Self::identifier_text(&name.get_text())),
            local_alias: alias.map(|alias| Self::identifier_text(&alias.get_text())),
            filler: filler.as_deref().map(Self::build_node_type_filler).transpose()?,
            span: Self::extract_span(cst),
        })
    }

    fn build_catalog_edge_type(cst: &EdgeTypeSpecificationContextAll) -> GqlResult<EdgeTypeSpecification> {
        let (name, kind, filler, direction, source, destination) = if let Some(pattern) = cst.edgeTypePattern() {
            let (filler, direction, source, destination) = Self::build_catalog_edge_pattern(&pattern)?;
            (
                pattern.edgeTypeName(),
                pattern.edgeKind(),
                Some(filler),
                direction,
                source,
                destination,
            )
        } else if let Some(phrase) = cst.edgeTypePhrase() {
            let body = Self::required(phrase.edgeTypePhraseFiller(), "edge type phrase")?;
            let kind = Self::required(phrase.edgeKind(), "edge kind")?;
            let pair = Self::required(
                phrase.endpointPairPhrase().and_then(|phrase| phrase.endpointPair()),
                "CONNECTING endpoint pair",
            )?;
            let (direction, source, destination) = Self::build_catalog_endpoint_pair(&pair, &kind)?;
            (
                body.edgeTypeName(),
                Some(kind),
                body.edgeTypeFiller(),
                direction,
                source,
                destination,
            )
        } else {
            return Self::parse_error("Unsupported catalog edge type");
        };

        let declared_kind = kind.as_deref().map(Self::build_catalog_edge_kind).transpose()?;
        Ok(EdgeTypeSpecification {
            type_name: name.map(|name| Self::identifier_text(&name.get_text())),
            declared_kind,
            direction,
            source,
            destination,
            filler: filler.as_deref().map(Self::build_edge_type_filler).transpose()?,
            span: Self::extract_span(cst),
        })
    }

    fn build_catalog_edge_kind(kind: &EdgeKindContextAll) -> GqlResult<EdgeTypeKind> {
        if kind.DIRECTED().is_some() {
            Ok(EdgeTypeKind::Directed)
        } else if kind.UNDIRECTED().is_some() {
            Ok(EdgeTypeKind::Undirected)
        } else {
            Self::parse_error("Unsupported catalog edge kind")
        }
    }

    fn build_catalog_edge_pattern<'input>(
        pattern: &EdgeTypePatternContextAll<'input>,
    ) -> GqlResult<(
        Rc<EdgeTypeFillerContextAll<'input>>,
        EdgeTypeDirection,
        EdgeTypeEndpoint,
        EdgeTypeEndpoint,
    )> {
        use EdgeTypeDirection::*;
        let (filler, direction, source, destination) = if let Some(undirected) = pattern.edgeTypePatternUndirected() {
            (
                undirected.arcTypeUndirected().and_then(|arc| arc.edgeTypeFiller()),
                Undirected,
                undirected.sourceNodeTypeReference(),
                undirected.destinationNodeTypeReference(),
            )
        } else {
            let directed = Self::required(pattern.edgeTypePatternDirected(), "directed edge type pattern")?;
            if let Some(right) = directed.edgeTypePatternPointingRight() {
                (
                    right.arcTypePointingRight().and_then(|arc| arc.edgeTypeFiller()),
                    PointingRight,
                    right.sourceNodeTypeReference(),
                    right.destinationNodeTypeReference(),
                )
            } else if let Some(left) = directed.edgeTypePatternPointingLeft() {
                (
                    left.arcTypePointingLeft().and_then(|arc| arc.edgeTypeFiller()),
                    PointingLeft,
                    left.sourceNodeTypeReference(),
                    left.destinationNodeTypeReference(),
                )
            } else {
                return Self::parse_error("Unsupported directed edge type pattern");
            }
        };

        let source = Self::required(source, "source node type reference")?;
        let destination = Self::required(destination, "destination node type reference")?;
        Ok((
            Self::required(filler, "edge type pattern filler")?,
            direction,
            Self::build_catalog_endpoint(
                source.sourceNodeTypeAlias().map(|alias| alias.get_text()),
                source.nodeTypeFiller().as_deref(),
                Self::extract_span(&*source),
            )?,
            Self::build_catalog_endpoint(
                destination.destinationNodeTypeAlias().map(|alias| alias.get_text()),
                destination.nodeTypeFiller().as_deref(),
                Self::extract_span(&*destination),
            )?,
        ))
    }

    fn build_catalog_endpoint(
        alias: Option<String>,
        filler: Option<&NodeTypeFillerContextAll>,
        span: Span,
    ) -> GqlResult<EdgeTypeEndpoint> {
        Ok(if let Some(alias) = alias {
            EdgeTypeEndpoint::Alias {
                name: Self::identifier_text(&alias),
                span,
            }
        } else {
            EdgeTypeEndpoint::Inline {
                filler: filler.map(Self::build_node_type_filler).transpose()?,
                span,
            }
        })
    }

    fn build_catalog_endpoint_pair(
        pair: &EndpointPairContextAll,
        kind: &EdgeKindContextAll,
    ) -> GqlResult<(EdgeTypeDirection, EdgeTypeEndpoint, EdgeTypeEndpoint)> {
        use EdgeTypeDirection::*;
        let (direction, source, destination) = if let Some(directed) = pair.endpointPairDirected() {
            if let Some(right) = directed.endpointPairPointingRight() {
                let connector = Self::required(right.connectorPointingRight(), "right endpoint connector")?;
                // TO is shared by the directed and undirected productions.
                let direction = if connector.TO().is_some() && kind.UNDIRECTED().is_some() {
                    Undirected
                } else {
                    PointingRight
                };
                (direction, right.sourceNodeTypeAlias(), right.destinationNodeTypeAlias())
            } else if let Some(left) = directed.endpointPairPointingLeft() {
                (
                    PointingLeft,
                    left.sourceNodeTypeAlias(),
                    left.destinationNodeTypeAlias(),
                )
            } else {
                return Self::parse_error("Unsupported directed CONNECTING pair");
            }
        } else if let Some(undirected) = pair.endpointPairUndirected() {
            let connector = Self::required(undirected.connectorUndirected(), "undirected endpoint connector")?;
            let direction = if connector.TO().is_some() && kind.DIRECTED().is_some() {
                PointingRight
            } else {
                Undirected
            };
            (
                direction,
                undirected.sourceNodeTypeAlias(),
                undirected.destinationNodeTypeAlias(),
            )
        } else {
            return Self::parse_error("Unsupported CONNECTING pair");
        };

        let source = Self::required(source, "CONNECTING source alias")?;
        let destination = Self::required(destination, "CONNECTING destination alias")?;
        Ok((
            direction,
            EdgeTypeEndpoint::Alias {
                name: Self::identifier_text(&source.get_text()),
                span: Self::extract_span(&*source),
            },
            EdgeTypeEndpoint::Alias {
                name: Self::identifier_text(&destination.get_text()),
                span: Self::extract_span(&*destination),
            },
        ))
    }

    fn build_node_type_filler(filler: &NodeTypeFillerContextAll) -> GqlResult<ElementTypeFiller> {
        let key_labels = filler
            .nodeTypeKeyLabelSet()
            .map(|key| Self::build_catalog_label_set(key.labelSetPhrase().as_deref(), Self::extract_span(&*key)))
            .transpose()?;
        let content = filler.nodeTypeImpliedContent();
        let labels = content
            .as_ref()
            .and_then(|body| body.nodeTypeLabelSet())
            .map(|labels| {
                let phrase = Self::required(labels.labelSetPhrase(), "node label set")?;
                Self::build_catalog_label_set(Some(&phrase), Self::extract_span(&*labels))
            })
            .transpose()?;
        let property_types = content
            .and_then(|body| body.nodeTypePropertyTypes())
            .and_then(|properties| properties.propertyTypesSpecification())
            .as_deref()
            .map(Self::build_catalog_property_types)
            .transpose()?;
        Ok(ElementTypeFiller {
            key_labels,
            labels,
            property_types,
            span: Self::extract_span(filler),
        })
    }

    fn build_edge_type_filler(filler: &EdgeTypeFillerContextAll) -> GqlResult<ElementTypeFiller> {
        let key_labels = filler
            .edgeTypeKeyLabelSet()
            .map(|key| Self::build_catalog_label_set(key.labelSetPhrase().as_deref(), Self::extract_span(&*key)))
            .transpose()?;
        let content = filler.edgeTypeImpliedContent();
        let labels = content
            .as_ref()
            .and_then(|body| body.edgeTypeLabelSet())
            .map(|labels| {
                let phrase = Self::required(labels.labelSetPhrase(), "edge label set")?;
                Self::build_catalog_label_set(Some(&phrase), Self::extract_span(&*labels))
            })
            .transpose()?;
        let property_types = content
            .and_then(|body| body.edgeTypePropertyTypes())
            .and_then(|properties| properties.propertyTypesSpecification())
            .as_deref()
            .map(Self::build_catalog_property_types)
            .transpose()?;
        Ok(ElementTypeFiller {
            key_labels,
            labels,
            property_types,
            span: Self::extract_span(filler),
        })
    }

    fn build_catalog_label_set(phrase: Option<&LabelSetPhraseContextAll>, span: Span) -> GqlResult<CatalogLabelSet> {
        let items = if let Some(phrase) = phrase {
            let labels = if let Some(label) = phrase.labelName() {
                vec![label]
            } else {
                Self::required(phrase.labelSetSpecification(), "catalog label set")?.labelName_all()
            };
            labels
                .iter()
                .map(|label| CatalogLabel {
                    name: Self::identifier_text(&label.get_text()),
                    span: Self::extract_span(&**label),
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(CatalogLabelSet { items, span })
    }

    fn build_catalog_property_types(cst: &PropertyTypesSpecificationContextAll) -> GqlResult<PropertyTypesSpecification> {
        let properties = cst
            .propertyTypeList()
            .map(|list| {
                list.propertyType_all()
                    .iter()
                    .map(|property| {
                        let name = Self::required(property.propertyName(), "property name")?;
                        let value_type = Self::required(
                            property.propertyValueType().and_then(|value| value.valueType()),
                            "property value type",
                        )?;
                        let marker = property.typed().map(|marker| {
                            if marker.DOUBLE_COLON().is_some() {
                                PropertyTypeMarker::DoubleColon
                            } else {
                                PropertyTypeMarker::Typed
                            }
                        });
                        Ok(PropertyTypeSpecification {
                            name: Self::identifier_text(&name.get_text()),
                            marker,
                            value_type: Self::build_value_type(&value_type)?,
                            span: Self::extract_span(&**property),
                        })
                    })
                    .collect::<GqlResult<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        Ok(PropertyTypesSpecification {
            properties,
            span: Self::extract_span(cst),
        })
    }
}
