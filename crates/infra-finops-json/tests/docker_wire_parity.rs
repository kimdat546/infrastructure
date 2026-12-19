use infra_finops_json::docker_wire::{Reply, inspect_contract, list_projection, summarize};
use serde_json::Value;

#[test]
fn independent_docker_wire_parity() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/migration/docker-wire-parity.json"
    ))
    .unwrap();
    assert_eq!(fixture["schema_version"], 1);
    let discovery = fixture["discovery"].as_array().unwrap();
    assert_eq!(discovery.len(), 14);
    for c in discovery {
        assert_eq!(
            summarize(c["kind"].as_str().unwrap(), &c["input"]).unwrap_or(Value::Null),
            c["expected"]
        );
    }
    let contract = fixture["contract"].as_array().unwrap();
    assert_eq!(contract.len(), 3);
    for c in contract {
        assert_eq!(inspect_contract(&c["input"]), c["expected"]);
    }
    let lists = fixture["lists"].as_array().unwrap();
    assert_eq!(lists.len(), 10);
    for c in lists {
        let replies: Vec<_> = c["replies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                if r["network"] == true {
                    Reply::Network
                } else {
                    let s = r["status"].as_u64().unwrap() as u16;
                    if r["invalid"] == true {
                        Reply::InvalidJson(s)
                    } else {
                        Reply::Json(s, &r["body"])
                    }
                }
            })
            .collect();
        let actual = list_projection(
            c["approved"].as_bool().unwrap(),
            "fixture-user",
            "fixture-pat",
            &replies,
        );
        assert_eq!(actual, c["expected"], "{}", c["name"]);
        assert!(!actual.to_string().contains("fixture-"));
    }
}
