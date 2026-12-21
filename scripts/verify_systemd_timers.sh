#!/usr/bin/env bash
# Read the checked-out Git tree; never boot the image or contact a manager.
set -euo pipefail
die() { echo "timer-verify: $*" >&2; exit 1; }
cd "$(dirname "$0")/.."
repo=$(pwd -P)
[[ $# == 0 ]] || die "no arguments accepted"
rev=$(git rev-parse --verify 'HEAD^{commit}')
if [[ ${GITHUB_ACTIONS:-} == true || -n ${GITHUB_SHA:-} ]]; then
    [[ ${GITHUB_SHA:-} == "$rev" ]] || die "checkout is not GITHUB_SHA"
fi
[[ $(uname -s) == Linux ]] || die "Linux required"
(( EUID != 0 )) || die "an unprivileged runner is required"
[[ ! -L .local ]] && git check-ignore -q .local/infra32-tmp || die "unsafe scratch"
umask 077
mkdir -p .local
work=$(mktemp -d "$repo/.local/systemd-verify.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR="$work/tmp"
mkdir "$TMPDIR"
analyze() {
    # Do not inherit alternate unit paths, logging overrides, DBus addresses, etc.
    env -i PATH=/usr/bin:/bin LC_ALL=C TZ=UTC TMPDIR="$TMPDIR" SYSTEMD_COLORS=0 \
        SYSTEMD_LOG_TARGET=console SYSTEMD_LOG_LEVEL=warning /usr/bin/systemd-analyze "$@"
}

# Ubuntu can include the stable distribution packaging revision in parentheses.
# Fail closed for RC/devel/git builds, ancient versions or unknown formats.
stable() {
    local re='^([1-9][0-9]{2})(\.[0-9]+)*(-[0-9]+(ubuntu[0-9]+(\.[0-9]+)*|[+~]deb[0-9]+u[0-9]+)?)?$'
    [[ $1 =~ $re ]] && (( BASH_REMATCH[1] >= 257 ))
}
check_version() {
    local header=${1%%$'\n'*} upstream package
    local re='^systemd[[:blank:]]+([^()[:space:]]+)([[:blank:]]+\(([^()[:space:]]+)\))?$'
    [[ $header =~ $re ]] || return 1
    upstream=${BASH_REMATCH[1]} package=${BASH_REMATCH[3]:-}
    stable "$upstream" && { [[ -z $package ]] || {
        stable "$package" && [[ ${upstream%%[.-]*} == "${package%%[.-]*}" ]]
    }; }
}
version=$(analyze --version) || die "systemd-analyze required"
check_version "$version" || die "unrecognized or unsupported systemd-analyze (stable 257+ required)"
printf 'systemd-analyze: %s; source: %s\n' "${version%%$'\n'*}" "$rev"

root=$work/root
units=$root/etc/systemd/system
mkdir -p "$units"
pair() {
    case "$1" in
        infra-pilot) kit=thinkpad ;;
        infra-vps) kit=vps ;;
        *) die "unknown unit" ;;
    esac
    name=$1
}
# Always address blobs by full commit + fixed path, not an installed unit or
# a rendered substitute. Confirm the real checkout and image agree with Git.
copy_unit() {
    local file=$1 path=deploy/$kit/$1 oid
    oid=$(git rev-parse "$rev:$path")
    [[ $(git ls-tree "$rev" -- "$path") == "100644 blob $oid"$'\t'"$path" ]] ||
        die "not a regular unit in Git: $path"
    [[ -f $path && ! -L $path ]] || die "missing checkout file: $path"
    git cat-file blob "$oid" > "$units/$file"
    chmod 0644 "$units/$file"
    cmp -s "$path" "$units/$file" &&
        [[ $(git hash-object --no-filters "$units/$file") == "$oid" ]] ||
        die "unit bytes differ: $path"
}
calendar() {
    local timer=$units/$name.timer service=$units/$name.service expression expected actual execstart
    [[ $(grep -E '^Unit=' "$timer") == "Unit=$name.service" ]] || die "wrong timer/service link"
    case "$name" in
        infra-pilot) execstart='/usr/bin/flock -n /var/lib/infra-pilot/tick.lock /opt/infra-pilot/infra-updater tick' ;;
        infra-vps) execstart='/usr/local/lib/infra-vps/infra-agent push vps' ;;
    esac
    [[ $(grep -E '^ExecStart=' "$service") == "ExecStart=$execstart" ]] || die "unexpected ExecStart"
    expression=$(sed -n 's/^OnCalendar=//p' "$timer")
    [[ $expression == '*-*-* *:00/5:00 UTC' ]] || die "unexpected calendar"
    analyze calendar --iterations=3 '--base-time=2026-12-21 23:59:59 UTC' "$expression" \
        > "$work/calendar" || die "calendar parser: $name"
    actual=$(sed -nE 's/^[[:space:]]*(Next elapse|Iteration #[0-9]+): [[:alpha:]]+ (.*)$/\2/p' "$work/calendar")
    expected=$'2026-12-22 00:00:00 UTC\n2026-12-22 00:05:00 UTC\n2026-12-22 00:10:00 UTC'
    [[ $actual == "$expected" ]] || die "incorrect UTC midnight elapses: $name"
    echo "calendar OK: $name"
}
for id in infra-pilot infra-vps; do
    pair "$id"
    for ext in timer service; do
        copy_unit "$name.$ext"
        (cd "$units" && sha256sum "$name.$ext")
    done
    calendar
done

# Even --root verify can try to create the host runtime in its absence. Do
# not invoke it in that case; neither this script nor the image supplies one.
[[ -d /run/systemd && ! -L /run/systemd ]] || die "missing real /run/systemd; cannot verify pairs"

# No host /etc, drop-ins, credentials or runtime copied. Only vendor target
# definitions for offline default dependencies; system.slice is implicit.
vendor=/usr/lib/systemd/system
mkdir -p "$root$vendor"
for dep in basic sysinit sockets timers paths slices shutdown local-fs local-fs-pre \
           swap umount network network-online time-set time-sync; do
    install -m 0644 "$vendor/$dep.target" "$root$vendor/$dep.target"
done
# Newer basic.target may want tmp.mount; some distributions omit it.
if [[ -f $vendor/tmp.mount ]]; then
    install -m 0644 "$vendor/tmp.mount" "$root$vendor/tmp.mount"
fi
install -m 0644 /usr/lib/os-release "$root/usr/lib/os-release"

# Build reviewed source, not a pre-existing binary or dirty worktree. Cargo
# registry/build temps stay in this run; no shared cache or exported artifact.
mkdir "$work/src"
git archive "$rev" | tar -x -C "$work/src"
(cd "$work/src" && CARGO_HOME="$work/cargo" CARGO_TARGET_DIR="$work/target" \
    cargo build --locked -p infra-native --bin infra-agent --bin infra-updater)
binary() {
    [[ -f $1 && -x $1 ]] || die "missing executable: $1"
    install -D -m 0755 "$1" "$root$2"
    [[ -x $root$2 ]] && cmp -s "$1" "$root$2" || die "incorrect isolated executable: $2"
}
binary /usr/bin/flock /usr/bin/flock
# systemd checks the executable, not the program in flock's argument list.
binary "$work/target/debug/infra-updater" /opt/infra-pilot/infra-updater
binary "$work/target/debug/infra-agent" /usr/local/lib/infra-vps/infra-agent

verify_pair() {
    (cd "$units" && analyze --system --generators=no --man=no --recursive-errors=no \
        --root="$root" verify "$name.timer" "$name.service") >"$work/verify.log" 2>&1
}
clean_pair() {
    verify_pair && [[ ! -s $work/verify.log ]] || {
        cat "$work/verify.log" >&2
        die "unit pair failed or emitted a warning: $name"
    }
}
control() {
    local file=$name.$1 from to key needle
    if [[ $1 == timer ]]; then
        from='DeferReactivation=yes'; key="Infra32Unknown${kit}Timer"; to="$key=yes"
        needle='Unknown key'
    else
        key="/infra32-missing-$name"
        from=$(grep '^ExecStart=' "$units/$file")
        # Keep the rest of the argv and change only its executable.
        to="ExecStart=$key ${from#* }"
        needle='not executable'
    fi
    # Each control starts from the positive pair. Change exactly one existing
    # directive in one copy; never edit Git units. A generic nonzero won't do.
    awk -v old="$from" -v new="$to" \
        '$0 == old { print new; n++; next } { print } END { if (n != 1) exit 1 }' \
        "$units/$file" > "$work/bad"
    install -m 0644 "$work/bad" "$units/$file"
    if verify_pair && [[ ! -s $work/verify.log ]]; then
        die "negative control unexpectedly verified without warnings: $file"
    fi
    if ! awk -v f="$file:" -v k="$key" -v n="$needle" \
        'index($0, f) && index($0, k) && index($0, n) { hit=1 } END { exit !hit }' "$work/verify.log"; then
        cat "$work/verify.log" >&2
        die "wrong negative diagnostic: $file"
    fi
    copy_unit "$file"
    echo "negative OK: $file ($needle)"
}
for id in infra-pilot infra-vps; do
    pair "$id"
    clean_pair
    control timer
    control service
    clean_pair
    echo "verified clean pair: $name"
done
echo "Both repository timer/service pairs verified; no service executed."
