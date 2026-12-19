//! Verify the original independent JSON and TSV oracles remain equivalent.
//! This does not generate expected values from the Rust implementation.
use serde_json::Value;

fn atom(v: &Value) -> String {
    match v {
        Value::Null => "~".into(),
        Value::String(s) => {
            assert!(!s.contains(['\t', '\n', '\r', ',', ';']));
            assert_ne!(s, "~");
            s.clone()
        }
        Value::Bool(_) | Value::Number(_) => v.to_string(),
        _ => panic!("invalid fixture atom"),
    }
}

fn fields(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|k| atom(&v[k]))
        .collect::<Vec<_>>()
        .join(",")
}

fn amounts(v: &Value) -> String {
    if v.is_null() {
        "~".into()
    } else {
        fields(v, &["gross_amount", "discount_amount", "net_amount"])
    }
}

fn rows(v: &Value, keys: &[&str]) -> String {
    if v.is_null() {
        "~".into()
    } else {
        v.as_array()
            .expect("fixture array")
            .iter()
            .map(|r| fields(r, keys))
            .collect::<Vec<_>>()
            .join(";")
    }
}

#[test]
fn independent_finops_fixture_formats_match() {
    let source: Value = serde_json::from_str(include_str!(
        "../../../fixtures/migration/finops-parity.json"
    ))
    .unwrap();
    assert_eq!(source["schema_version"], 1);
    let mut output = String::new();
    let day_keys = ["ts", "workersRequests", "workersKVReads"];
    let cases = source["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 16);
    for c in cases {
        let i = &c["input"];
        let e = &c["expected"];
        let mut row = vec![atom(&c["provider"]), atom(&c["name"])];
        match c["provider"].as_str().unwrap() {
            "github" => row.extend([
                atom(&i["status"]),
                (!i["link"].is_null()).to_string(),
                rows(
                    &i["rows"],
                    &[
                        "date",
                        "product",
                        "sku",
                        "unitType",
                        "quantity",
                        "grossAmount",
                        "discountAmount",
                        "netAmount",
                    ],
                ),
                atom(&e["status"]),
                atom(&e["endpoint_status"]),
                atom(&e["coverage"]),
                amounts(&e["totals"]),
                amounts(&e["returned_rows_totals"]),
                atom(&e["quota"]),
                atom(&e["remaining_credit"]),
                atom(&e["invoice"]),
                atom(&e["currency"]),
            ]),
            "cloudflare" => row.extend([
                atom(&i["status"]),
                atom(&i["result"]["rows"]),
                rows(&i["result"]["data"], &day_keys),
                atom(&e["status"]),
                atom(&e["endpoint_status"]),
                atom(&e["coverage_complete"]),
                atom(&e["invalid_rows"]),
                atom(&e["truncated"]),
                rows(&e["days"], &day_keys),
                atom(&e["returned_subscription_sum_usd"]),
                atom(&e["quota"]),
                atom(&e["invoice"]),
            ]),
            "combined" => row.extend([
                atom(&i["scenario"]),
                atom(&e["status"]),
                atom(&e["github_status"]),
                atom(&e["cloudflare_status"]),
                atom(&e["quota"]),
                atom(&e["spending_guard_verified"]),
                atom(&e["new_jobs_allowed"]),
                atom(&e["invoice"]),
            ]),
            _ => panic!("unknown fixture provider"),
        }
        output.push_str(&row.join("\t"));
        output.push('\n');
    }
    assert_eq!(
        output,
        include_str!("../../../fixtures/migration/finops-parity.tsv")
    );
}
