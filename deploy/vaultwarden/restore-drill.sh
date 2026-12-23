#!/bin/bash
# Isolated restore workstation only. Never supply a live data directory.
set -euo pipefail
umask 077
exec 3>&2 2>/dev/null
step=config
fail() { printf 'restore failed: %s\n' "$step" >&3; exit 1; }
[[ $# == 2 || ( $# == 3 && $3 == --prepare ) ]] || fail
# macOS /usr/bin/openssl may be LibreSSL. Select an installed OpenSSL 3
# explicitly, or resolve openssl on PATH. Never pass credentials on the CLI.
ossl=${VW_OPENSSL:-openssl}
if ! v=$("$ossl" version) || [[ $v != 'OpenSSL 3.'* ]]; then
    printf 'restore requires OpenSSL 3; set VW_OPENSSL to its executable\n' >&3
    exit 1
fi
object=$1; expected=$2
[[ $object =~ ^recent/[0-9]{8}T[0-9]{6}Z-[0-9a-f]{16}\.cms$ || $object =~ ^monthly/[0-9]{4}-(0[1-9]|1[012])\.cms$ ]] || fail
[[ $expected =~ ^[a-f0-9]{64}$ ]] || fail
: "${VW_RESTORE_PARENT:?}" "${VW_BUCKET:?}" "${VW_CERT:?}" "${VW_KEY:?}" "${RCLONE_CONFIG:?}"
[[ $VW_BUCKET =~ ^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$ ]] || fail
python3 -I -B - "$VW_RESTORE_PARENT" "$VW_KEY" "$RCLONE_CONFIG" <<'PY'
import os, stat, sys
from pathlib import Path
base, key, config = map(Path, sys.argv[1:])
if not base.is_absolute() or not base.is_dir() or base.is_symlink(): raise ValueError()
def private(p, modes):
    s = p.lstat()
    if s.st_uid != os.geteuid() or stat.S_IMODE(s.st_mode) not in modes:
        raise ValueError()
private(base, {0o700})
# Refuse a live/previous Vaultwarden data tree, including an accidental
# private work subdirectory under it. Never write into a nonempty drill parent.
if base.resolve() != base or any(base.iterdir()): raise ValueError()
for parent in (base, *base.parents):
    if any((parent/n).exists() for n in ('db.sqlite3', 'rsa_key.pem')): raise ValueError()
for p in (key, config):
    if not stat.S_ISREG(p.lstat().st_mode): raise ValueError()
    private(p, {0o400, 0o600})
PY
work=$(mktemp -d "$VW_RESTORE_PARENT/.drill-XXXXXXXXXX")
finish() {
    rc=$?
    trap - EXIT INT TERM HUP
    rm -rf -- "$work" || rc=1
    if (( rc != 0 )); then printf 'restore failed: %s\n' "$step"; fi
    exit "$rc"
}
trap finish EXIT
trap 'exit 1' INT TERM HUP
step=download
rclone --config "$RCLONE_CONFIG" --retries 1 --low-level-retries 1 --s3-no-check-bucket \
    copyto "r2vault:$VW_BUCKET/$object" "$work/archive.cms" >/dev/null
step=receipt
sum=$("$ossl" dgst -sha256 -r "$work/archive.cms")
[[ ${sum%% *} == "$expected" ]] || exit 1
step=decrypt
# Only consume plaintext after OpenSSL has verified the complete GCM tag and
# exited successfully. Refuse non-AuthEnvelopedData before trying a private key.
header=$(od -An -tx1 -N15 "$work/archive.cms" | tr -d ' \n')
[[ $header == 3080060b2a864886f70d0109100117 ]] || exit 1
"$ossl" cms -decrypt -binary -inform DER -in "$work/archive.cms" -recip "$VW_CERT" \
    -inkey "$VW_KEY" -out "$work/archive.tgz"
step=validate
python3 -I -B - "$work" "${3-}" <<'PY'
# Validate members while streaming; never extract links or normalize away "..".
# No SQLite binary or Python needed on the source VPS.
import os, shutil, sqlite3, sys, tarfile
from pathlib import Path
work = Path(sys.argv[1])
out = work / 'candidate'
out.mkdir(mode=0o700)
seen = set()
total = 0
with tarfile.open(work / 'archive.tgz', 'r|gz') as archive:
    for m in archive:
        parts = m.name.split('/')
        if (m.name in seen or len(seen) >= 100000 or len(m.name) > 1024
            or any(p in ('', '.', '..') or any(ord(c) < 32 for c in p) for p in parts)):
            raise ValueError()
        seen.add(m.name)
        if parts[0] in ('rsa_key.pem', 'config.json', 'db.sqlite3'):
            if len(parts) != 1 or not m.isfile(): raise ValueError()
        elif parts[0] in ('attachments', 'sends'):
            if len(parts) == 1 and not m.isdir(): raise ValueError()
        else: raise ValueError()
        if not (m.isdir() or m.isfile()) or m.sparse or m.size < 0: raise ValueError()
        total += m.size
        if total > 8 * 1024**3: raise ValueError()
        dest = out.joinpath(*parts)
        if m.isdir(): dest.mkdir(mode=0o700, parents=True, exist_ok=True)
        else:
            dest.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            with dest.open('xb') as f, archive.extractfile(m) as src:
                shutil.copyfileobj(src, f, 65536)
            if dest.stat().st_size != m.size: raise ValueError()
if not {'db.sqlite3', 'rsa_key.pem'} <= seen or not (out/'rsa_key.pem').stat().st_size:
    raise ValueError()
db = sqlite3.connect((out/'db.sqlite3').as_uri() + '?mode=ro&immutable=1', uri=True)
try:
    db.execute('PRAGMA trusted_schema=OFF')
    db.execute('PRAGMA query_only=ON')
    if db.execute('PRAGMA integrity_check').fetchall() != [('ok',)]: raise ValueError()
    counts = []
    for table in ('users', 'ciphers', 'organizations'):
        kind = db.execute("SELECT type, sql FROM sqlite_schema WHERE name=?", (table,)).fetchone()
        if not kind or kind[0] != 'table' or not kind[1].upper().startswith('CREATE TABLE'):
            raise ValueError()
        counts.append((table, db.execute('SELECT COUNT(*) FROM ' + table).fetchone()[0]))
finally: db.close()
if sys.argv[2] == '--prepare':
    # Never merge into, rename over, or remove pre-existing data. Atomic mkdir
    # acquires a new, dedicated destination owned by this invocation.
    dest = work.parent/'verified-restore'
    dest.mkdir(mode=0o700)
    try:
        out.rename(dest/'data')
    except BaseException:
        dest.rmdir()
        raise
for table, n in counts: print(f'{table}={n}')
PY
