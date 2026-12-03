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

use crate::ast::*;

fn span() -> Span {
    Span {
        start_line: 1,
        start_col: 1,
        end_line: 1,
        end_col: 1,
    }
}

#[test]
fn return_projection_serialization_distinguishes_wildcard_from_items() {
    let wildcard = ReturnProjection::Wildcard;
    let wildcard_json = serde_json::to_value(&wildcard).unwrap();
    assert_eq!(wildcard_json, serde_json::json!({ "kind": "wildcard" }));
    assert!(matches!(
        serde_json::from_value::<ReturnProjection>(wildcard_json).unwrap(),
        ReturnProjection::Wildcard
    ));

    let items = ReturnProjection::Items(vec![ReturnItem {
        expression: Expression::Literal(Literal::Integer(1)),
        alias: Some("one".to_string()),
        span: span(),
    }]);
    let items_json = serde_json::to_value(&items).unwrap();
    assert_eq!(items_json["kind"], "items");
    assert_eq!(items_json["items"].as_array().unwrap().len(), 1);
    assert!(matches!(
        serde_json::from_value::<ReturnProjection>(items_json).unwrap(),
        ReturnProjection::Items(decoded) if decoded.len() == 1
    ));
}
