# Vaultwarden: encrypted VPS backup to a private R2 bucket

**Owner-operated; nothing here is installed or enabled by CI.** Back up a running
SQLite Vaultwarden to R2 only. Recovery requires the off-host private key.
Keep a second way to recover that key even if this Vaultwarden is unavailable.

## What is copied, and what is not

The configured Docker label **and** named volume must select exactly one running
container; its `/data` mount must be that volume. A changing container name is
not a selector. `snapshot.sh` calls the image's own `/vaultwarden backup` with
a clean environment and a private directory on that volume. With 1.37.1 this
uses SQLite's `VACUUM INTO`. A source symlink points at the live database so
SQLite sees committed WAL transactions; the backup is written in the isolated
directory. The command must exit zero and produce **one** new regular file
matching the native backup naming convention and SQLite header. A version
banner is diagnostic, not an acceptance test. Recheck this contract after an
image upgrade; do not fall back to copying the active DB.

The archive contains `db.sqlite3`, `rsa_key.pem`, and, if present,
`attachments/`, `sends/`, and `config.json`. No icon cache, live WAL/SHM,
other backups or host configuration. The database snapshot is consistent;
the files outside SQLite are copied and compared, not part of a filesystem-wide
transaction. Schedule during low activity. After a disaster check attachments
and Sends against the restored DB, not just SQLite row counts.

CMS AuthEnvelopedData streams the archive with AES-256-GCM and wraps the
one-use content key with RSA-OAEP/SHA-256. This uses OpenSSL already on the
VPS; neither a password nor the decrypting key is needed there. Ordinary
failure cleans the private container stage; host transfer scratch holds
ciphertext only. On SIGKILL or power loss, plaintext can remain in a mode-0700
directory in the volume until the next run verifies its intent, ownership
marker and inactive writer. A missing marker, changed volume or busy writer
means **stop and investigate**. Never remove guessed DB backups or glob the
volume. Use private, encrypted storage; unlinking files is not secure erasure.
The Docker daemon and host root are trusted.

## Prepare the owner workstation and bucket

1. On an encrypted, owner-only workstation, use OpenSSL **3.x** with CMS/GCM.
   Generate a dedicated recipient; do not reuse Vaultwarden's own RSA key.
   Run in a new private directory. Let OpenSSL prompt for the private PEM
   passphrase (not a command argument, environment value or shell-history entry):

   ```sh
   umask 077
   openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -aes-256-cbc -out recipient.key.pem
   openssl req -new -x509 -sha256 -days 730 -subj '/CN=vault-backup-recipient' \
     -key recipient.key.pem -out recipient.crt
   openssl x509 -in recipient.crt -noout -fingerprint -sha256 -enddate
   ```

   Record the certificate fingerprint and keep a recoverable copy of the
   **encrypted PEM**, matching certificate and passphrase off the VPS.
   For the Mac workflow keep the encrypted PEM as a private Keychain item
   and an independently accessible Bitwarden recovery copy (secure attachment
   or secure note). Test retrieval before removing the working copy. If the
   only Bitwarden instance is the one being backed up, it is **not** an
   independent recovery method. Never paste the key into chat, tickets or Git.
   Only the public `recipient.crt` and its checked fingerprint go to the VPS.

2. On the separate owner/admin workstation select the intended account and
   dedicated private Standard R2 bucket. Keep public access disabled. List
   existing rules first. For a new bucket add (do not replace) these rules;
   use installed, trusted Wrangler with the [documented positional syntax](https://developers.cloudflare.com/workers/wrangler/commands/r2/):

   ```sh
   # BUCKET is set locally by the owner. Inspect the selected bucket before writes.
   wrangler r2 bucket lock list "$BUCKET"
   wrangler r2 bucket lifecycle list "$BUCKET"
   wrangler r2 bucket lock add "$BUCKET" vault-recent-lock recent/ --retention-days 30
   wrangler r2 bucket lock add "$BUCKET" vault-monthly-lock monthly/ --retention-days 366
   wrangler r2 bucket lifecycle add "$BUCKET" vault-recent-expire recent/ --expire-days 30
   wrangler r2 bucket lifecycle add "$BUCKET" vault-monthly-expire monthly/ --expire-days 366
   wrangler r2 bucket lock list "$BUCKET"
   wrangler r2 bucket lifecycle list "$BUCKET"
   ```

   Days are relative to the object, not the calendar: 366 days covers twelve
   calendar months including leap years and may retain one extra day. There is
   no exact variable-length calendar-year flag. Confirm enabled rules, exact
   prefixes (including slash) and absence of conflicting rules. Keep the default
   incomplete-multipart cleanup. [Lock](https://developers.cloudflare.com/r2/buckets/bucket-locks/)
   blocks overwrite/delete during retention and takes precedence over expiration;
   [lifecycle](https://developers.cloudflare.com/r2/buckets/object-lifecycles/)
   removes eligible objects asynchronously, not precisely at midnight.
   Do not remove locks to fix an upload or during uninstall.

3. Create an R2 S3 credential with **Object Read & Write**, scoped to this
   bucket only, for uploading and read-back. It must have no bucket-management
   permissions. Use a separate bucket-only **Object Read** credential for the
   recovery workstation ([R2 token guide](https://developers.cloudflare.com/r2/api/tokens/)).
   The writer credential alone is *not* write-once: verify locks independently
   before relying on it. Use disposable, non-sensitive test objects under
   both locked prefixes to verify the writer cannot delete/replace them;
   never test destruction on a real backup. Check that objects in another
   bucket cannot be read and that the token cannot change rules. Review free
   allowance, object sizes, reads and retained storage before activation;
   admission to a free tier is not a cost guarantee.

## Install on the VPS (owner only)

Prerequisites: Linux systemd, Bash, GNU coreutils (`stat`, `date`, `sync -f`,
`mv -T`, `sha256sum`), util-linux `flock`, Docker client/socket, OpenSSL 3
with CMS, and rclone supporting S3 user metadata, `--immutable` and
`lsjson --stat --metadata`. The image needs a working native backup command,
`/bin/sh`, `env -i`, `flock`, `sync -f`, `od`, `tr`, `find -quit`, `diff -qr`,
tar/gzip and basic file utilities. No host sqlite3, age, Python or AWS CLI is
required for backup. Verify these inside the exact selected image after upgrades.
The owner checked container tools, OpenSSL 3.5.4 and the rclone 1.60.1 metadata
shape separately; this is not a production restore test.

From the reviewed release, install in a root shell. Do not run these commands
as part of CI. Edit selectors and credentials privately (never in shell args).
Use `rclone config` to configure a remote named `r2vault`: backend S3,
provider Cloudflare, private bucket endpoint from R2 settings, region auto,
env auth disabled. Treat the entire config as a secret.

```sh
umask 077
install -d -m 0700 /etc/infra-vault-backup /var/lib/infra-vault-backup
install -d -m 0755 /usr/local/libexec/infra-vault-backup
install -m 0755 deploy/vaultwarden/{backup,snapshot}.sh /usr/local/libexec/infra-vault-backup/
install -m 0600 deploy/vaultwarden/backup.env.example /etc/infra-vault-backup/backup.env
install -m 0644 recipient.crt /etc/infra-vault-backup/recipient.crt
rclone config --config /etc/infra-vault-backup/rclone.conf
chmod 0600 /etc/infra-vault-backup/rclone.conf
install -m 0644 deploy/vaultwarden/infra-vault-backup.{service,timer} /etc/systemd/system/
systemd-analyze verify /etc/systemd/system/infra-vault-backup.{service,timer}
```

Replace example label, volume and bucket in the environment file. Check the
selector against a running container and its actual mount; never select by
a name suffix or use a guessed first match. State, config and cert are owned
by the service user (root); cert must not be group/world writable. Docker
socket access is root-equivalent; do not give ordinary users this role.
The service has a 50-minute timeout, 320 MiB soft / 512 MiB hard memory
limits and a private temp directory. The process inside the container is
charged there, not to the backup service. Allow space in the source volume
for the DB snapshot and optional copies, and in host state for two ciphertext
files; load-test large vaults separately.

After locks, quota, selectors and key custody are checked, start **one**
scheduled service manually, inspect exit/status and complete a workstation
drill before enabling the timer:

```sh
systemctl daemon-reload
systemctl start infra-vault-backup.service
systemctl show infra-vault-backup.service -p Result -p ExecMainStatus
cat /var/lib/infra-vault-backup/status
# Only after a successful independent restore:
systemctl enable --now infra-vault-backup.timer
systemctl list-timers infra-vault-backup.timer
```

At 03:00 UTC daily the persistent timer checks a 72-hour slot anchored at
03:00 UTC on the Unix epoch. A **verified** backup consumes the slot; failed
runs leave it open for the next daily tick. A successful retry can therefore
be closer than 72 hours to the following slot boundary. An elapsed timer
while powered off catches up once on activation; missed historical slots
are not replayed. A host lock prevents overlap. No tight retry loop. An
explicit owner invocation without `--scheduled` bypasses the slot, not the
lock. No success during an entire month means no monthly for that month.

Check `last_success_unix`, `result` and the bounded `vaultwarden_version`
in root-only status (version of last success, or `unknown`); do not treat
timer activity as proof. Watch for stale success independently. A warning
or failed status needs investigation, not deletion of receipts or intents.
Recent keys are unique; the first successful monthly uses `monthly/YYYY-MM.cms`.
When its acknowledgment was lost, recovery verifies the recorded intent and
existing object. With a missing local intent/receipt and an existing monthly,
hold; reconcile against independent receipts before any owner recovery.
The script never deletes an R2 object.

## Isolated restore drill (Linux or Mac)

Use Python 3 with sqlite3/tarfile, Bash, rclone and OpenSSL **3**. On macOS
`/usr/bin/openssl` can be LibreSSL. If Homebrew OpenSSL 3 is already installed,
set `export VW_OPENSSL="$(brew --prefix openssl@3)/bin/openssl"` and verify
`"$VW_OPENSSL" version`; otherwise obtain OpenSSL 3 by the owner's approved
installation method. Missing/wrong OpenSSL fails before download. Use an
encrypted workstation with room for the ciphertext, decrypted tar and verified
contents; disable shell tracing, avoid screen sharing, keep core dumps off.

Configure the read-only rclone remote under the same remote name. Export
`VW_BUCKET`, `VW_CERT` (matching public cert), and `RCLONE_CONFIG` (private
0400/0600 regular file). Select **one** expected object key. Prefer the SHA-256
from an independently retained verified receipt (digest, bytes, key). If VPS
receipts were lost, recover its stored metadata without printing the entire
object or any credentials:

```sh
set -euo pipefail
object=monthly/YYYY-MM.cms  # replace with an actual retained monthly or recent key
sha=$(rclone --config "$RCLONE_CONFIG" --s3-no-check-bucket lsjson --stat --metadata \
  "r2vault:$VW_BUCKET/$object" | python3 -Ic '
import json,re,sys
v=json.load(sys.stdin).get("Metadata",{}).get("vw-ciphertext-sha256")
if not isinstance(v,str) or not re.fullmatch("[0-9a-f]{64}",v): sys.exit(1)
print(v)')
```

Missing metadata is **not** a reason to bless the downloaded file's own digest.
Size and SHA-256 compare transfer bytes; a multipart ETag is not this digest.
Metadata on the same object is not independent evidence of provenance. GCM
authenticates ciphertext integrity on decrypt, **not the sender**: anyone
with the public cert can encrypt a different archive. Keep receipts out of
band and verify the expected object and certificate independently.

On the isolated workstation create a fresh mode-0700 key directory and an
entirely separate empty 0700 restore directory. On macOS canonicalize paths
(`/var` can be a symlink). In a dedicated Bash subshell:

```sh
(
  set -euo pipefail; set +x; umask 077; ulimit -c 0
  kdir=$(mktemp -d); kdir=$(cd "$kdir" && pwd -P)
  trap 'rm -f -- "$kdir/recipient.key"; rmdir -- "$kdir"' EXIT
  trap 'exit 1' HUP INT TERM
  VW_RESTORE_PARENT=$(mktemp -d); VW_RESTORE_PARENT=$(cd "$VW_RESTORE_PARENT" && pwd -P)
  export VW_RESTORE_PARENT VW_KEY="$kdir/recipient.key"
  # Owner-only: retrieve the encrypted PEM into the stdin of openssl pkey.
  # Example setup: dedicated generic Keychain item holds encrypted ASCII PEM.
  # -w writes the item to the pipe, never to terminal, argv, env or history.
  security find-generic-password -s vault-backup-recipient-pem -w |
    "${VW_OPENSSL:-openssl}" pkey -out "$VW_KEY"
  chmod 0600 "$VW_KEY"
  bash deploy/vaultwarden/restore-drill.sh "$object" "$sha"
  rmdir "$VW_RESTORE_PARENT"
)
```

If Keychain does not return a parseable PEM, **stop**. To use the independent
Bitwarden copy or recover on Linux, export only that encrypted attachment to
a private 0600 temporary file on encrypted storage, run
`openssl pkey -in <encrypted-PEM-path> -out "$VW_KEY"` and enter its passphrase
interactively; include the exported file in the same trap cleanup. Never
export an entire vault, put a PEM/passphrase in shell arguments or upload
the private key to the VPS. A SIGKILL/power loss can leave temporary files;
inspect your private drill directory and remove only your own remnants.

Default drill downloads one ciphertext, checks SHA-256 and the CMS envelope,
waits for authenticated decryption to complete, validates archive paths/types
and limits, then opens SQLite read-only, runs `PRAGMA integrity_check` and
reports only row counts for users, ciphers and organizations. Nonzero exit
means failure; no partial data should be used. The default removes its
private scratch. The drill is capped at 100,000 entries and 8 GiB expanded
member data; review separately if the vault outgrows it.

## Disaster recovery, rotation and removal

* **Prepare, never overlay.** With owner approval repeat the drill with
  `--prepare` in a separate empty 0700 directory, and omit its final `rmdir`.
  Successful output is under `verified-restore/data`. Use a **new empty named
  volume**, preserving the original deployment/volume intact. No WAL/SHM or
  old files should be added. Copy all prepared members with correct ownership
  for that exact image; use the known-good matching Vaultwarden image and
  separately recovered deployment configuration. Never start two writers on
  the same volume.
* **Validate before promotion.** In an isolated non-public deployment with
  outbound side effects disabled, test startup, sample login/unlock,
  attachment access and expected counts privately. Promote in an approved
  maintenance window, fencing old writes and recording the last-good volume
  and configuration. A backup cannot recover writes made after its snapshot.
  If promotion fails, stop/fence the candidate first and switch back to the
  untouched original. After new writes, rollback is a reconciliation decision,
  not an automatic volume flip. Remove drill plaintext only after review.
* **Rotate.** From the admin workstation issue a new credential scoped only
  to the same bucket, replace the VPS root-only rclone config atomically, run
  and verify a backup plus read-only restore, then revoke the old credential.
  Rotate the restore token separately. For a new recipient generate an entirely
  new key pair off-host, escrow it and install only its verified public cert.
  Record rotation time/fingerprint. Test a new backup with the new key and
  an old backup with its old key; retain each old key/cert for as long as any
  corresponding copy may need recovery. Existing monthly objects do not change.
* **Uninstall.** Disable/stop the timer, let an in-flight service finish and
  verify no writer remains. Remove only the installed unit files and scripts;
  reload systemd. Revoke the writer token. Retain status, receipts, private
  recovery credentials and all objects/lock/lifecycle rules through retention.
  Never purge the bucket/volume or remove objects as part of uninstall.

**Evidence boundary:** CI uses a fake Docker/backup API and local object store
with a real SQLite WAL, real OpenSSL and ShellCheck. It does not operate a
real Coolify container or verify R2 retention, permissions, quotas, performance,
macOS Keychain, or successful recovery of any user vault. Those are owner
acceptance checks before relying on the backup.
