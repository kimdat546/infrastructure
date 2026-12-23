#!/usr/bin/env bash
# Generates fixtures/migration/mcp-service-tokens.json: synthetic Cloudflare
# Access assertions signed by a throwaway RSA key that is deleted on exit.
# Only the public JWK and signed synthetic tokens are written. Each run creates
# a new key, so expected results never come from the Rust code under test.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
mkdir -p .local
tmp=$(mktemp -d .local/mcp-service-keys.XXXXXXXX)
trap 'rm -rf "$tmp"' EXIT
openssl genrsa -out "$tmp/k.pem" 2048 2>/dev/null
b64url() { openssl base64 -A | tr '+/' '-_' | tr -d '='; }
n=$(openssl pkey -in "$tmp/k.pem" -pubout -outform DER | node -e '
  const key = require("node:crypto").createPublicKey({ key: require("node:fs").readFileSync(0), format: "der", type: "spki" });
  process.stdout.write(key.export({ format: "jwk" }).n);')
sign() { # $1 header json, $2 payload json
  local h p s
  h=$(printf '%s' "$1" | b64url)
  p=$(printf '%s' "$2" | b64url)
  s=$(printf '%s.%s' "$h" "$p" | openssl dgst -sha256 -sign "$tmp/k.pem" | b64url)
  printf '%s.%s.%s' "$h" "$p" "$s"
}
H='{"alg":"RS256","typ":"JWT","kid":"svc-fixture-key"}'
ISS='"iss":"https://fixture.cloudflareaccess.com"'
A=$(printf 'a%.0s' $(seq 64)); B=$(printf 'b%.0s' $(seq 64))
T='"iat":99990,"nbf":99990,"exp":100300'
# Opaque supplemental claims are synthetic, not inputs into the trust decision.
SVC='"common_name":"allowed-svc.access","sub":"","type":"app","policy_id":"fixture-policy","fixture_internal":"unused"'
USER_ID='"email":"fixture@example.test","sub":"user-id","type":"app"'
LIFE='"iat":99990,"exp":100890'
case_line() { # name accepted kind client payload
  printf '    {"name":"%s","accepted":%s,"kind":"%s","client_id":%s,"token":"%s"}' \
    "$1" "$2" "$3" "$4" "$(sign "$H" "$5")"
}
{
  printf '{\n  "source": "scripts/gen_mcp_service_tokens.sh (throwaway key, deleted)",\n'
  printf '  "service_allowlist": ["allowed-svc.access"],\n  "owner": "fixture@example.test",\n'
  printf '  "jwk": {"kty":"RSA","n":"%s","e":"AQAB","kid":"svc-fixture-key","alg":"RS256","use":"sig"},\n' "$n"
  printf '  "cases": [\n'
  case_line service_ok true service '"allowed-svc.access"' "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line service_not_allowlisted false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"other-svc.access\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line service_wrong_aud false none null "{$ISS,\"aud\":[\"$B\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line service_aud_string true service '"allowed-svc.access"' "{$ISS,\"aud\":\"$A\",$SVC,$T}"; printf ',\n'
  case_line service_access_shape true service '"allowed-svc.access"' "{$ISS,\"aud\":\"$A\",$SVC,$LIFE}"; printf ',\n'
  case_line service_singleton_no_nbf true service '"allowed-svc.access"' "{$ISS,\"aud\":[\"$A\"],$SVC,$LIFE}"; printf ',\n'
  case_line service_wrong_aud_string false none null "{$ISS,\"aud\":\"$B\",$SVC,$LIFE}"; printf ',\n'
  case_line service_two_audiences false none null "{$ISS,\"aud\":[\"$A\",\"$B\"],$SVC,$LIFE}"; printf ',\n'
  case_line service_nbf_future false none null "{$ISS,\"aud\":\"$A\",$SVC,$LIFE,\"nbf\":100001}"; printf ',\n'
  case_line service_nbf_string false none null "{$ISS,\"aud\":\"$A\",$SVC,$LIFE,\"nbf\":\"99990\"}"; printf ',\n'
  case_line service_nbf_null false none null "{$ISS,\"aud\":\"$A\",$SVC,$LIFE,\"nbf\":null}"; printf ',\n'
  case_line service_ttl_901 false none null "{$ISS,\"aud\":\"$A\",$SVC,\"iat\":99990,\"exp\":100891}"; printf ',\n'
  case_line service_future_iat false none null "{$ISS,\"aud\":\"$A\",$SVC,\"iat\":100001,\"exp\":100890}"; printf ',\n'
  case_line service_shape_email false none null "{$ISS,\"aud\":\"$A\",$SVC,$LIFE,\"email\":\"fixture@example.test\"}"; printf ',\n'
  case_line service_unlisted_string_aud false none null "{$ISS,\"aud\":\"$A\",\"common_name\":\"other-svc.access\",\"sub\":\"\",\"type\":\"app\",$LIFE}"; printf ',\n'
  case_line user_aud_string false none null "{$ISS,\"aud\":\"$A\",$USER_ID,$T}"; printf ',\n'
  case_line user_no_nbf false none null "{$ISS,\"aud\":[\"$A\"],$USER_ID,$LIFE}"; printf ',\n'
  case_line service_wrong_issuer false none null "{\"iss\":\"https://other.cloudflareaccess.com\",\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line service_with_email false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"email\":\"fixture@example.test\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line service_org_type false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"org\",$T}"; printf ',\n'
  case_line service_long_lived false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"app\",\"iat\":99990,\"nbf\":99990,\"exp\":186400}"; printf ',\n'
  case_line service_expired false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"allowed-svc.access\",\"sub\":\"\",\"type\":\"app\",\"iat\":99000,\"nbf\":99000,\"exp\":99900}"; printf ',\n'
  case_line service_empty_cn false none null "{$ISS,\"aud\":[\"$A\"],\"common_name\":\"\",\"sub\":\"\",\"type\":\"app\",$T}"; printf ',\n'
  case_line user_ok true user null "{$ISS,\"aud\":[\"$A\"],\"email\":\"fixture@example.test\",\"sub\":\"user-id\",\"type\":\"app\",$T}"; printf ',\n'
  case_line user_client_claim true user '"claude-code"' "{$ISS,\"aud\":[\"$A\"],\"email\":\"fixture@example.test\",\"sub\":\"user-id\",\"client_id\":\"claude-code\",\"type\":\"app\",$T}"; printf ',\n'
  case_line user_wrong_email false none null "{$ISS,\"aud\":[\"$A\"],\"email\":\"other@example.test\",\"sub\":\"user-id\",\"type\":\"app\",$T}"
  printf '\n  ]\n}\n'
} > fixtures/migration/mcp-service-tokens.json
printf '%s\n' 'wrote fixtures/migration/mcp-service-tokens.json'
