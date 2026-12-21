import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkKit, checkPair, expression, serviceName, timerName } from './thinkpad-units.ts';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';

const file = (p: string) => readFileSync(new URL('../' + p, import.meta.url), 'utf8');
const kit = new URL('../deploy/thinkpad/', import.meta.url);
const kitEntries = readdirSync(kit, {withFileTypes: true});
checkKit(kitEntries); // reject symlinks before reading the two fixed filenames
const timerFile = fileURLToPath(new URL(timerName, kit));
const serviceFile = fileURLToPath(new URL(serviceName, kit));
const unit = readFileSync(timerFile, 'utf8'), service = readFileSync(serviceFile, 'utf8');
const day = 86400, step = 300, end = 1_800_000_000; // UTC five-minute boundary
const next = (t: number) => (Math.floor(t / step) + 1) * step;

test('repo pair: one UTC trigger, enrollment on both units, locked bounded oneshot', () => {
  checkPair(unit, service);
});

test('repo pair: reject extra activation, wrong service/guard and weakened execution', () => {
  function changed(text: string, from: string, to: string) {
    assert.ok(text.includes(from));
    return text.replace(from, to);
  }
  for (const [before, after] of [
    ['[Timer]', '[Timer]\nOnBootSec=1min'],
    ['[Install]', '[Timer]\nOnActiveSec=1s\n[Install]'],
    ['[Timer]', '[Timer]\nOnCalendar=hourly'],
    ['Unit=infra-pilot.service', 'Unit=other.service'],
    ['ConditionPathExists=', '#ConditionPathExists='],
    ['ConditionPathExists=', 'ConditionPathExists=|'],
    ['WantedBy=timers.target', 'WantedBy=timers.target\nAlso=other.timer'],
  ]) {
    const bad = changed(unit, before, after);
    assert.throws(() => checkPair(bad, service));
  }
  for (const [before, after] of [
    ['ConditionPathExists=', '#ConditionPathExists='],
    ['Type=oneshot', 'Type=simple'],
    [' -n ', ' '],
    ['tick.lock', 'other.lock'],
    ['ExecStart=/usr/bin/flock -n /var/lib/infra-pilot/tick.lock ', 'ExecStart='],
    ['TimeoutStartSec=120', '#TimeoutStartSec=120'],
    ['TimeoutStartSec=120', 'TimeoutStartSec=infinity'],
    ['[Service]', '[Service]\nRestart=on-success'],
    ['[Service]', '[Service]\nExecStart=/usr/bin/true'],
    ['[Service]', '[Service]\nExecStartPost=/usr/bin/true'],
    ['[Service]', '[Install]\nWantedBy=multi-user.target\n[Service]'],
  ]) {
    const bad = changed(service, before, after);
    assert.throws(() => checkPair(unit, bad));
  }
  for (const [name, regular] of [
    ['second.timer', true], ['infra-pilot.path', true], ['infra-pilot.socket', true],
    ['infra-pilot.service.d', false], ['infra-alias.service', false],
  ] as const) {
    assert.throws(() => checkKit([...kitEntries, {name, isFile: () => regular}]));
  }
});

const analyzeEnv = {PATH: process.env.PATH, LC_ALL: 'C', TZ: 'UTC', SYSTEMD_COLORS: '0'};
function analyze(args: string[], tmp?: string) {
  return spawnSync('systemd-analyze', args, {
    encoding: 'utf8', timeout: 30_000, env: tmp ? {...analyzeEnv, TMPDIR: tmp} : analyzeEnv,
  });
}
function missingOnMac(err?: Error) {
  return process.platform === 'darwin' && (err as NodeJS.ErrnoException)?.code === 'ENOENT';
}

test('actual calendar parser: three dated UTC ticks across midnight', t => {
  const expr = unit.match(/^OnCalendar=(.*)$/m)?.[1];
  assert.equal(expr, expression);
  const run = analyze(['calendar', '--iterations=3', '--base-time=2026-12-21 23:59:59 UTC', expr]);
  if (missingOnMac(run.error)) return t.skip('NOT RUN: macOS without systemd-analyze calendar');
  assert.ifError(run.error); // ENOENT on Linux or any other launch error is a failure
  assert.equal(run.status, 0, run.stderr);
  const elapsed = [...run.stdout.matchAll(/(?:Next elapse|Iteration #\d+): \w+ ([\d-]+ [\d:]+ UTC)/g)];
  assert.deepEqual(elapsed.map(m => m[1]), [
    '2026-12-22 00:00:00 UTC', '2026-12-22 00:05:00 UTC', '2026-12-22 00:10:00 UTC',
  ]);
});

test('actual 257+ verifier: both repository units (not the target manager)', t => {
  const version = analyze(['--version']);
  if (missingOnMac(version.error)) return t.skip('NOT RUN: macOS without systemd-analyze verify');
  assert.ifError(version.error);
  assert.equal(version.status, 0, version.stderr);
  const major = /^systemd (\d+)\b/m.exec(version.stdout);
  assert.ok(major, 'unrecognized systemd-analyze version');
  if (Number(major[1]) < 257) return t.skip('NOT RUN: unit pair requires 257+, found ' + major[1]);
  // System-scope verify initializes manager state. In a minimal container it may
  // try to create /run/systemd even with --root; do not create host directories.
  const runtime = statSync('/run/systemd', {throwIfNoEntry: false});
  if (!runtime) {
    const why = '257+ pair verification needs a provisioned system-scope /run/systemd';
    assert.ok(!process.env.CI && !process.env.GITHUB_ACTIONS, why);
    return t.skip('NOT RUN: ' + why);
  }
  assert.ok(runtime.isDirectory(), 'invalid systemd runtime directory');
  const local = fileURLToPath(new URL('../.local/', import.meta.url));
  mkdirSync(local, {recursive: true});
  const tmp = mkdtempSync(join(local, 'thinkpad-verify-'));
  try {
    // Fail on warnings in the named units; do not run generators, man checks or services.
    const run = analyze(['--generators=no', '--man=no', '--recursive-errors=no', 'verify',
      timerFile, serviceFile], tmp);
    assert.ifError(run.error);
    assert.equal(run.status, 0, run.stderr);
    t.diagnostic('systemd-analyze ' + major[1] + ' verified the repository pair only');
  } finally { rmSync(tmp, {recursive: true, force: true}); }
});

// Synthetic seconds only. DeferReactivation: after dispatch and completion,
// take the next UTC grid point, not completion + step. A delayed wake coalesces
// elapsed opportunities; it does not loop over each missed expiry.
function calendar(anchor: number, count: number,
  runtime = (_i: number) => 0, dispatch = (due: number, _i: number) => due,
  busyUntil = -Infinity) {
  const samples: number[] = [];
  for (let i = 0; i < count;) {
    const due = next(anchor);
    const started = dispatch(due, i);
    assert.ok(started >= due);
    if (started < busyUntil) { anchor = busyUntil; continue; }
    samples.push(started);
    anchor = started + runtime(i++);
  }
  return samples;
}

test('activation before/on/after a tick, restart, retained anchor, overrun and suspend', () => {
  for (const [start, expected] of [[299, 300], [300, 600], [301, 600]]) {
    assert.deepEqual(calendar(start, 2), [expected, expected + step]); // fresh activation
  }
  // If the previous service inactive timestamp survives a timer restart, the
  // next due time can be in the past even with Persistent=no (systemd 257).
  assert.deepEqual(calendar(302, 3, () => 4, due => Math.max(due, 1190)),
    [1190, 1200, 1500]); // possible close pair, not one start per missed slot
  assert.deepEqual(calendar(1180, 2), [1200, 1500]); // cold start after downtime, no stamp
  // A pre-existing instance spans the first deadline. No start at 300 or on exit at 350.
  assert.deepEqual(calendar(299, 2, () => 4, due => due, 350), [600, 900]);
  // Long-running oneshot spans two ticks. Neither parallel starts nor replay on exit.
  assert.deepEqual(calendar(299, 3, i => i === 0 ? 630 : 1), [300, 1200, 1500]);
  assert.deepEqual(calendar(299, 3, () => 2, due => Math.max(1180, due)),
    [1180, 1200, 1500]); // time asleep: one pending expiry on resume
});

const ddl = file('apps/telemetry/history.sql');
const query = file('crates/infra-finops-json/src/placement_window.sql')
  .replace("unixepoch('now')", 'CAST(? AS INTEGER)');

// Evaluate the checked-in M6 SQL against synthetic observation timestamps
// as visible at each cutoff. No network, no systemd manager and no D1.
function sweep(times: number[]) {
  const db = new DatabaseSync(':memory:');
  try {
    db.exec(ddl);
    const add = db.prepare("INSERT INTO machine_metrics(node,observed) VALUES('thinkpad-e480',?)");
    const sql = db.prepare(query);
    let i = 0;
    return Array.from({length: step}, (_, phase) => {
      const cutoff = end + phase;
      while (i < times.length && times[i] <= cutoff) add.run(times[i++]);
      const row = sql.all(cutoff).find(r => r.node === 'thinkpad-e480')!;
      return {n: Number(row.n), slots: Number(row.slots_5m), gap: Number(row.max_gap_s)};
    });
  } finally { db.close(); }
}

test('deactivation + runtime/delay drifts; UTC does not accumulate them', () => {
  const base = end - day - 2 * step; // start before the window, include both rolling edges
  const old: number[] = [];
  // d7c30af8: active + 15s first, then inactive + 5min; choose 7s of the
  // allowed 0..15s delay and zero additional coalescing throughout.
  for (let t = base + 15 + 7; t < end + step; t += 4 + step + 7) old.push(t);
  const fixed = calendar(base, 292, () => 4, due => due + 1);
  const oldRows = sweep(old), fixedRows = sweep(fixed);
  assert.equal(fixed[287] - fixed[0], 287 * step);
  assert.equal(old[270] - old[0] - 270 * step, 270 * 11);
  assert.deepEqual([...new Set(oldRows.map(r => r.n))].sort(), [277, 278]);
  assert.ok(oldRows.every(r => r.slots === r.n));
  assert.ok(fixedRows.every(r => r.n === 288 && r.slots === 288 && r.gap === 300));
});

test('all 300 rolling cutoff phases: starts are not distinct M6 slots', () => {
  const base = end - day - 2 * step;
  for (const jitter of [1, 15]) {
    const rows = sweep(calendar(base, 292, () => 4, (due, i) => due + (i % 2) * jitter));
    assert.ok(rows.every(r => r.n === 288 && r.gap === step + jitter));
    // Alternating timestamp offsets cross the right-closed slot edge when the
    // cutoff phase lies in [0,jitter); duplicate occupancy leaves empty slots.
    rows.forEach((r, phase) => assert.equal(r.slots, phase < jitter ? 144 : 288));
  }
  const clean = calendar(base, 292);
  const interrupted = sweep(clean.filter(t => t < end - 7200 || t >= end - 5400));
  assert.ok(interrupted.every(r => r.n === 282 && r.slots === 282 && r.gap === 2100));
});
