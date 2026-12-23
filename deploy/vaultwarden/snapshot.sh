#!/bin/sh
# Sent on stdin to /bin/sh in the selected container, not installed in it.
# stdout is exclusively the archive pipe, never a log. Positional paths are
# constants in backup.sh; offline tests substitute an isolated fixture.
set -eu
umask 077
data=$1
binary=$2
mode=$3
nonce=$4
owner=$5
case "$nonce:$owner" in *[!a-f0-9:]*) exit 1;; esac
[ "${#nonce}" = 32 ] && [ "${#owner}" = 32 ] || exit 1
[ -d "$data" ] && [ ! -L "$data" ] || exit 1
stage="$data/.infra-vw-$nonce"
if [ "$mode" = recover ]; then
    [ ! -L "$stage" ] || exit 1
    [ -e "$stage" ] || exit 0
    [ -d "$stage" ] || exit 1
    exec 8<"$stage"
    flock -n 8 || exit 1
    [ -f "$stage/.owner" ] && [ ! -L "$stage/.owner" ] || exit 1
    IFS= read -r marker <"$stage/.owner" || exit 1
    [ "$marker" = "$owner" ] || exit 1
    rm -rf -- "$stage"
    exit 0
fi
[ "$mode" = create ] || exit 1
for n in db.sqlite3 rsa_key.pem; do
    [ -s "$data/$n" ] && [ -f "$data/$n" ] && [ ! -L "$data/$n" ] || exit 1
done
# Exclusive mkdir; a collision is not ours and must never install a cleanup trap.
mkdir -m 700 "$stage" || exit 1
finish() { rc=$?; trap - EXIT; rm -rf -- "$stage" || exit 1; exit "$rc"; }
trap finish EXIT
trap 'exit 1' INT HUP TERM
exec 8<"$stage"
flock -n 8 || exit 1
printf '%s\n' "$owner" >"$stage/.owner"
sync -f "$stage"
# In 1.37.1 the CLI uses VACUUM INTO in the supplied database path's parent.
# SQLite itself resolves the source symlink to the real DB (including WAL).
# This gives every invocation exclusive ownership of its output directory.
ln -s "$data/db.sqlite3" "$stage/source.sqlite3"
env -i PATH=/usr/bin:/bin DATA_FOLDER="$stage" CONFIG_FILE="$stage/no-config.json" \
    DATABASE_URL="$stage/source.sqlite3" "$binary" backup </dev/null >/dev/null
set -- "$stage"/db_????????_??????.sqlite3
[ "$#" -eq 1 ] && [ -s "$1" ] && [ -f "$1" ] && [ ! -L "$1" ] || exit 1
# Accept just one new output in our exclusive directory; nothing is selected
# by version alone. Check the complete SQLite header, including its terminal NUL.
for item in "$stage"/* "$stage"/.[!.]* "$stage"/..?*; do
    [ -e "$item" ] || [ -L "$item" ] || continue
    case "$item" in "$1"|"$stage/.owner"|"$stage/source.sqlite3") ;; *) exit 1 ;; esac
done
header=$(od -An -tx1 -N16 "$1" | tr -d ' \n')
[ "$header" = 53514c69746520666f726d6174203300 ] || exit 1
mv "$1" "$stage/db.sqlite3"
set -- db.sqlite3
for n in rsa_key.pem attachments sends config.json; do
    src="$data/$n"
    [ ! -L "$src" ] || exit 1
    if [ ! -e "$src" ]; then [ "$n" != rsa_key.pem ] || exit 1; continue; fi
    case "$n" in
        attachments|sends) [ -d "$src" ] || exit 1 ;;
        *) [ -f "$src" ] || exit 1 ;;
    esac
    bad=$(find "$src" ! -type d ! -type f -print -quit) || exit 1
    [ -z "$bad" ] || exit 1
    cp -PR "$src" "$stage/$n"
    bad=$(find "$stage/$n" ! -type d ! -type f -print -quit) || exit 1
    [ -z "$bad" ] || exit 1
    diff -qr "$src" "$stage/$n" >/dev/null
    set -- "$@" "$n"
done
# Only explicit members. Neither source.sqlite3 nor WAL, SHM or icon_cache.
tar -C "$stage" -czf - "$@"
