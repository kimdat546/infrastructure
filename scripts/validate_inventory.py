#!/usr/bin/env python3
"""Offline validation only: no network or external dependencies."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def load(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))

cloud = load("inventory/cloud.json")
g = cloud["github"]
assert g["public"] + g["private"] == g["accessible_repositories"]
projects = load("inventory/projects.json")
assert len(projects["vercel"]) == cloud["vercel"]["projects"]
servers = load("inventory/servers.json")["servers"]
thinkpad = next(s for s in servers if s["id"] == "thinkpad-e480")
assert len(set(thinkpad["container_names"])) == thinkpad["running_containers"]
docker = load("inventory/docker-sandbox.json")
assert abs(docker["settled_balance"] - docker["accrued_compute"] - docker["available_to_spend"]) < 0.011
assert abs(sum(docker["current_period_compute_by_size"].values()) - docker["accrued_compute"]) < 0.011
cost = load("policies/costs.json")
assert cost["monthly_incremental_cash_budget"] == 0 and not cost["allow_paid_overage"]
assert not cost["usage_unknown_is_zero"]
assert not load("policies/compute.json")["docker_sandbox"]["enabled"]
assert not load("policies/deployment.json")["enabled"]
assert not load("policies/security.json")["public_admin_ports"]
load("inventory/connections.json")
workflows = ROOT / ".github" / "workflows"
assert not workflows.exists() or not any(p.suffix in (".yaml", ".yml") for p in workflows.rglob("*"))
print("Phase 1 inventory and policy checks passed (offline).")
