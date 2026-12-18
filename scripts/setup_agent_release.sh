#!/usr/bin/env bash
# One-time setup using the owner's authenticated GitHub CLI. No Node required.
set -euo pipefail
set +x
unset GH_DEBUG
export GH_HOST=github.com
repo=kimdat546/infrastructure
envname=agent-release
base="repos/$repo/environments/$envname"
[[ $(gh api user --jq .login) == kimdat546 ]]
[[ $(gh api "repos/$repo" --jq '.permissions.admin and (.default_branch=="main")') == true ]]
names=$(gh api --paginate "repos/$repo/environments?per_page=100" --jq '.environments[].name')
if ! grep -ixq "$envname" <<<"$names"; then
  printf '%s' '{"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' | gh api -X PUT "$base" --input - >/dev/null
fi
[[ $(gh api "$base" --jq '.deployment_branch_policy.custom_branch_policies') == true ]]
rules=$(gh api "$base/deployment-branch-policies" --jq '.total_count')
if [[ $rules == 0 ]]; then
  gh api -X POST "$base/deployment-branch-policies" -f name=main -f type=branch >/dev/null
fi
[[ $(gh api "$base/deployment-branch-policies" --jq '.total_count==1 and .branch_policies[0].name=="main" and .branch_policies[0].type=="branch"') == true ]]
names=$(gh api --paginate "$base/secrets" --jq '.secrets[].name')
if grep -ixq AGENT_RELEASE_KEY <<<"$names"; then
  echo 'Existing secret. Refusing to rotate.' >&2
  exit 1
fi
umask 077
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
openssl genpkey -algorithm ED25519 -out "$dir/key"
der=$(openssl pkey -in "$dir/key" -pubout -outform DER | od -An -tx1 -v | tr -d ' \n')
[[ $der =~ ^302a300506032b6570032100([0-9a-f]{64})$ ]]
public=${BASH_REMATCH[1]}
gh variable set AGENT_RELEASE_PUBLIC --env "$envname" -R "$repo" --body "$public"
gh secret set AGENT_RELEASE_KEY --env "$envname" -R "$repo" < "$dir/key"
echo "Release public key: $public"
