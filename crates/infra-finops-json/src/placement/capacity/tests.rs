use super::*;

const NOW: u64 = 1_800_000_000;
const EXAMPLE: &str =
    include_str!("../../../../../fixtures/placement/machine-capacity-v1.example.json");

fn status(id: &str, at: u64) -> Value {
    let p = json!({"schema":1,"node":id,"observed":at,"cpu_bp":1500,
        "memory_bytes":[8589934592_u64,4294967296_u64],"root_bytes":[128849018880_u64,96636764160_u64],
        "uptime_s":42,"network_bps":null});
    json!({"node":id,"observed":at,"payload":p.to_string()})
}

fn inputs() -> Value {
    let audit: Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/placement/minevo-audit.json"
    ))
    .unwrap();
    json!({"now":NOW,"latest":FLEET.map(|id| status(id, NOW)),
        "window":audit["metrics"]["rows"]})
}

fn view(packet: &Value) -> Value {
    project(&serde_json::to_vec(packet).unwrap()).unwrap()
}

#[test]
fn example_is_exact_and_window_matches_existing_projection() {
    let packet = inputs();
    let v = view(&packet);
    assert_eq!(v, serde_json::from_str::<Value>(EXAMPLE).unwrap());
    let window = evidence::project(&packet["window"], NOW).unwrap();
    for (i, id) in FLEET.iter().enumerate() {
        let machine = &v["machines"][i];
        assert_eq!(machine["machine_id"].as_str(), Some(*id));
        assert_eq!(machine["window_24h"], window["machines"][i]);
        assert!(machine["ram_allocatable_bytes"].is_null());
    }
    assert_eq!(v["machines"][0]["latest"]["age_s"], 0);
    assert_eq!(v["machines"][0]["latest"]["freshness"], "fresh");

    assert!(v["cost"]["incremental_usd"].is_null());
    assert_eq!(v["quota"]["status"], "unknown");
    assert_eq!(v["reserved"], false);
    assert_eq!(v["execution_authorized"], false);
}

#[test]
fn latest_age_boundaries_and_missing_machine() {
    let mut p = inputs();
    p["latest"] = json!([status("mac", NOW - 420), status("vps", NOW - 421)]);
    let v = view(&p);
    assert_eq!(v["machines"][0]["latest"]["freshness"], "fresh");
    assert_eq!(v["machines"][0]["latest"]["age_s"], 420);
    assert_eq!(v["machines"][1]["latest"], missing("no_status_row"));
    assert_eq!(v["machines"][2]["latest"]["freshness"], "stale");
    assert_eq!(v["machines"][2]["latest"]["age_s"], 421);
    assert_eq!(v["machines"][2]["latest"]["cpu_used_pct"], 15.0);

    let row = &mut p["latest"][0];
    let mut sample: Value = serde_json::from_str(row["payload"].as_str().unwrap()).unwrap();
    sample["cpu_bp"] = json!(0);
    sample["memory_bytes"] = json!([512, 0]);
    sample["root_bytes"] = json!([1000, 0]);
    row["payload"] = json!(sample.to_string());
    let v = view(&p);
    let latest = &v["machines"][0]["latest"];
    assert_eq!(latest["cpu_used_pct"], 0.0);
    assert_eq!(latest["ram_available_bytes"], 0);
    assert_eq!(latest["root_available_bytes"], 0);
}

#[test]
fn malformed_local_rows_never_become_zero_or_echo_input() {
    let mut p = inputs();
    let row = &mut p["latest"][0];
    let mut sample: Value = serde_json::from_str(row["payload"].as_str().unwrap()).unwrap();
    sample["cpu_bp"] = json!("PRIVATE");
    sample["memory_bytes"] = json!([128, 129]);
    sample["root_bytes"] = json!(false);
    sample["log"] = json!("PRIVATE");
    row["payload"] = json!(sample.to_string());
    let v = view(&p);
    let latest = &v["machines"][0]["latest"];
    assert_eq!(latest["ram_total_bytes"], 128);
    assert!(latest["cpu_used_pct"].is_null());
    assert!(latest["ram_available_bytes"].is_null());
    assert!(latest["root_available_bytes"].is_null());
    assert!(!v.to_string().contains("PRIVATE"));
    let duplicate = sample.to_string().replacen('{', r#"{"cpu_bp":100,"#, 1);
    p["latest"][0]["payload"] = json!(duplicate);
    assert_eq!(view(&p)["machines"][0]["latest"], missing("invalid_status"));
    p["latest"][0] = status("mac", NOW + 1);
    assert_eq!(view(&p)["machines"][0]["latest"], missing("future_sample"));
    p["latest"][0]["node"] = json!("thinkpad-e480");
    assert_eq!(view(&p)["machines"][0]["latest"], missing("no_status_row"));
    p["latest"][0] = status("mac", NOW);
    p["latest"][0]["observed"] = json!(NOW - 1);
    assert_eq!(view(&p)["machines"][0]["latest"], missing("invalid_status"));
    p["latest"][0]["observed"] = json!(false);
    assert_eq!(view(&p)["machines"][0]["latest"], missing("invalid_time"));
}

#[test]
fn bounded_packet_rejects_wrong_shape_and_decoded_duplicate_keys() {
    let p = inputs();
    let raw = p.to_string().replacen('{', r#"{"n\u006fw":42,"#, 1);
    assert!(project(raw.as_bytes()).is_none());
    assert!(project(&[b' '; 32_769]).is_none());
    for key in ["latest", "window", "now"] {
        let mut bad = p.clone();
        bad[key] = json!("PRIVATE");
        assert!(project(bad.to_string().as_bytes()).is_none());
    }
    let mut bad = p;
    bad["window"][0]["as_of"] = json!(NOW - 1);
    assert!(project(bad.to_string().as_bytes()).is_none());
}
