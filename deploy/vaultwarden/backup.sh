#!/bin/bash
# No live-service credentials in arguments; suppress tool diagnostics (vault
# names, file paths or endpoint responses) and report only bounded stage names.
set -euo pipefail
umask 077
exec 2>/dev/null
step=config
die() { printf 'backup failed: %s\n' "$step"; exit 1; }
trap 'die' ERR
[[ $# == 0 || ( $# == 1 && $1 == --scheduled ) ]] || die
: "${VW_STATE_DIR:?}" "${VW_LABEL:?}" "${VW_VOLUME:?}" "${VW_BUCKET:?}" "${VW_CERT:?}" "${RCLONE_CONFIG:?}"
[[ $VW_LABEL =~ ^[a-zA-Z0-9_.-]+=[a-zA-Z0-9_.-]+$ && $VW_VOLUME =~ ^[a-zA-Z0-9_][a-zA-Z0-9_.-]*$ ]] || die
[[ $VW_BUCKET =~ ^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$ ]] || die
state=$VW_STATE_DIR
[[ $state = /* && -d $state && ! -L $state && $(stat -c '%u:%a' "$state") == "$EUID:700" ]] || die
[[ -f $RCLONE_CONFIG && ! -L $RCLONE_CONFIG && $(stat -c '%u:%a' "$RCLONE_CONFIG") == "$EUID:600" ]] || die
[[ -f $VW_CERT && ! -L $VW_CERT && $(stat -c %u "$VW_CERT") == "$EUID" ]] || die
certmode=$(stat -c %a "$VW_CERT"); (( (8#$certmode & 022) == 0 )) || die
openssl x509 -in "$VW_CERT" -noout -checkend 0 >/dev/null
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
step=lock
exec 9>>"$state/lock"
flock -n 9 || die
last=0
last_version=unknown
version_re='^[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}$'
if [[ -e $state/status ]]; then
    mapfile -t status <"$state/status"
    [[ (${#status[@]} == 2 || ${#status[@]} == 3) && ${status[0]} =~ ^last_success_unix=(0|[1-9][0-9]{0,9})$ && ${status[1]} =~ ^result=(ok|failed|running)$ ]] || die
    last=${status[0]#*=}
    if (( ${#status[@]} == 3 )); then
        [[ ${status[2]} == vaultwarden_version=* ]] || die
        last_version=${status[2]#*=}
        [[ $last_version == unknown || $last_version =~ $version_re ]] || die
    fi
fi
now=$(date -u +%s)
[[ $now =~ ^[1-9][0-9]{8,9}$ ]] || die
(( now >= last )) || die
# Globally anchored 72h UTC slots; do not restart the cadence at month boundaries.
slot=$(( (now-10800)/259200 ))
# The atomic success status is the ONLY slot receipt; failures and interruptions
# leave the prior success intact. There is no separate early reservation.
if [[ ${1-} == --scheduled && ! -e $state/snapshot.intent ]] &&
    (( last > 0 && (last-10800)/259200 == slot )); then exit 0; fi
work=$(mktemp -d "$state/.run-XXXXXXXXXX")
write_status() {
    printf 'last_success_unix=%s\nresult=%s\nvaultwarden_version=%s\n' "$1" "$2" "$3" >"$work/status" &&
        mv -T "$work/status" "$state/status" && sync -f "$state"
}
finish() {
    rc=$?
    trap - ERR EXIT HUP TERM INT
    if (( rc != 0 )); then write_status "$last" failed "$last_version" || :; printf 'backup failed: %s\n' "$step"; fi
    rm -rf -- "$work" || rc=1
    exit "$rc"
}
trap finish EXIT
trap 'exit 1' HUP TERM INT
trap - ERR
write_status "$last" running "$last_version"
step=container
ids=$(docker ps --no-trunc --filter "label=$VW_LABEL" --filter "volume=$VW_VOLUME" --format '{{.ID}}')
[[ $ids =~ ^[0-9a-f]{64}$ ]] || exit 1
mount=$(docker inspect --format '{{range .Mounts}}{{if eq .Destination "/data"}}{{.Type}}:{{.Name}}{{end}}{{end}}' "$ids")
[[ $mount == "volume:$VW_VOLUME" ]] || exit 1
# Docker exec is a separate process in the running container. After unclean
# shutdown recover *only* a journaled directory with a matching private marker
# on the same configured volume. A still-running writer or mismatched marker
# means HOLD; no enumeration, guessed names, or deletion of old user backups.
context=$(printf '%s\0%s' "$VW_VOLUME" "$VW_LABEL" | sha256sum); context=${context%% *}
if [[ -e $state/snapshot.intent ]]; then
    step=snapshot-recovery
    read -r prev_context nonce marker extra <"$state/snapshot.intent"
    [[ $prev_context == "$context" && $nonce =~ ^[a-f0-9]{32}$ && $marker =~ ^[a-f0-9]{32}$ && -z $extra ]] || exit 1
    docker exec -i "$ids" /bin/sh -s -- /data /vaultwarden recover "$nonce" "$marker" <"$root/snapshot.sh" >/dev/null
    rm -- "$state/snapshot.intent"; sync -f "$state"
fi
if [[ ${1-} == --scheduled ]] && (( last > 0 && (last-10800)/259200 == slot )); then
    write_status "$last" ok "$last_version"; exit 0
fi
# Informational only. Never print arbitrary image output or reject a working
# backup based on the version banner. Preserve only a bounded numeric release.
version=unknown
if banner=$(docker exec "$ids" /vaultwarden --version); then
    banner=${banner%%$'\n'*}
    candidate=${banner#Vaultwarden }
    if [[ $banner == "Vaultwarden $candidate" && $candidate =~ $version_re ]]; then version=$candidate; fi
fi
nonce=$(openssl rand -hex 16); marker=$(openssl rand -hex 16)
printf '%s %s %s\n' "$context" "$nonce" "$marker" >"$work/pending"
mv -T "$work/pending" "$state/snapshot.intent"; sync -f "$state"
step=snapshot-or-encryption
# AuthEnvelopedData/GCM; OAEP SHA-256 key transport. Stream the archive;
# the host scratch directory contains only ciphertext and operational metadata.
docker exec -i "$ids" /bin/sh -s -- /data /vaultwarden create "$nonce" "$marker" <"$root/snapshot.sh" |
    openssl cms -encrypt -binary -stream -aes-256-gcm -outform DER -recip "$VW_CERT" \
        -keyopt rsa_padding_mode:oaep -keyopt rsa_oaep_md:sha256 -out "$work/archive.cms"
rm -- "$state/snapshot.intent"; sync -f "$state"
digest() { local s; s=$(sha256sum "$1") || return 1; printf '%s' "${s%% *}"; }
bytes=$(stat -c %s "$work/archive.cms"); (( bytes > 0 )) || exit 1
hash=$(digest "$work/archive.cms")
remote="r2vault:$VW_BUCKET"
rcmd() { rclone --config "$RCLONE_CONFIG" --retries 1 --low-level-retries 1 --transfers 1 \
    --checkers 1 --s3-no-check-bucket --s3-upload-concurrency 1 "$@"; }
verify() {
    # Never treat ETag as a SHA-256 (multipart ETags differ). Bounded RAM,
    # full read-back of ciphertext; no files/contents sent to the journal.
    # Check the recovery digest on the immutable object, separately from the
    # transfer itself. rclone lsjson --stat --metadata emits a JSON object.
    local meta
    meta=$(rcmd lsjson --stat --metadata "$remote/$1") || return 1
    grep -E "^[[:space:]]*\"vw-ciphertext-sha256\":[[:space:]]*\"$3\"[,]?[[:space:]]*$" <<<"$meta" >/dev/null || return 1
    rm -f -- "$work/check.cms"
    rcmd copyto "$remote/$1" "$work/check.cms" >/dev/null &&
        [[ $(stat -c %s "$work/check.cms") == "$2" && $(digest "$work/check.cms") == "$3" ]]
}
stamp=$(date -u -d "@$now" +%Y%m%dT%H%M%SZ); month=$(date -u -d "@$now" +%Y-%m)
name="recent/$stamp-$(openssl rand -hex 8).cms"
mkdir -p "$state/receipts"
receipt() {
    printf '%s %s %s\n' "$1" "$2" "$3" >"$work/receipt" &&
        mv -T "$work/receipt" "$4" && sync -f "$state"
}
step=recent-upload
rcmd copyto --immutable --metadata --metadata-set "vw-ciphertext-sha256=$hash" "$work/archive.cms" "$remote/$name" >/dev/null
step=recent-readback
verify "$name" "$bytes" "$hash" || exit 1
receipt "$hash" "$bytes" "$name" "$state/receipts/${name#recent/}.txt"
key="monthly/$month.cms"; intent="$state/month-$month.intent"; kept="$state/receipts/month-$month.txt"
step=monthly-status
# Never adopt an unexplained old object or overwrite it, even if the account
# is misconfigured. Recover the exact pre-upload local intent after a failure.
found=$(rcmd lsf "$remote" --files-only --recursive --max-depth 2 --include "/$key")
[[ -z $found || $found == "$key" ]] || exit 1
if [[ -e $kept ]]; then
    [[ $found == "$key" ]] || exit 1
elif [[ -n $found ]]; then
    [[ -f $intent ]] || exit 1
    read -r oldsha oldsize oldkey extra <"$intent"
    [[ $oldsha =~ ^[0-9a-f]{64}$ && $oldsize =~ ^[1-9][0-9]*$ && $oldkey == "$key" && -z $extra ]] || exit 1
    verify "$key" "$oldsize" "$oldsha" || exit 1
    mv -T "$intent" "$kept"; sync -f "$state"
else
    receipt "$hash" "$bytes" "$key" "$intent"
    step=monthly-upload
    rcmd copyto --immutable --metadata --metadata-set "vw-ciphertext-sha256=$hash" "$work/archive.cms" "$remote/$key" >/dev/null
    step=monthly-readback
    verify "$key" "$bytes" "$hash" || exit 1
    mv -T "$intent" "$kept"; sync -f "$state"
fi
step=state
write_status "$now" ok "$version"
printf 'backup verified\n'
