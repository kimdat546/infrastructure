import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';

const file = (p: string) => readFileSync(new URL('../' + p, import.meta.url), 'utf8');
const unit = file('deploy/thinkpad/infra-pilot.timer');
const day = 86400, step = 300, end = 1_800_000_000; // UTC five-minute boundary
const next = (t: number) => (Math.floor(t / step) + 1) * step;

test('one calendar source; same enrollment guard and service', () => {
  const options = unit.split('[Timer]')[1].split('[Install]')[0].split('\n')
    .filter(line => line.trim() && !line.startsWith('#')).sort();
  assert.deepEqual(options, [
    'AccuracySec=1s', 'DeferReactivation=yes', 'OnCalendar=*-*-* *:00/5:00 UTC',
    'Persistent=no', 'RandomizedDelaySec=0', 'Unit=infra-pilot.service',
  ]);
  assert.match(unit, /^ConditionPathExists=\/etc\/infra-pilot\/enrolled$/m);
});

test('installed calendar parser crosses UTC midnight on the configured schedule', t => {
  const expr = unit.match(/^OnCalendar=(.*)$/m)?.[1];
  assert.ok(expr);
  const run = spawnSync('systemd-analyze', ['calendar', '--iterations=3',
    '--base-time=2026-12-21 23:59:59 UTC', expr], {
    encoding: 'utf8', env: {...process.env, TZ: 'UTC', LC_ALL: 'C'},
  });
  if (run.error && 'code' in run.error && run.error.code === 'ENOENT') {
    t.skip('no systemd-analyze; parser not verified here');
    return;
  }
  assert.equal(run.status, 0, run.stderr);
  const elapsed = [...run.stdout.matchAll(/(?:Next elapse|Iteration #\d+): .*? (\d\d:\d\d:\d\d) UTC/g)];
  assert.deepEqual(elapsed.map(m => m[1]), ['00:00:00', '00:05:00', '00:10:00']);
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
