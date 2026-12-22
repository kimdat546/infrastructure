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
  assert.deepEqual(calendar(1180, 2), [1200, 1500]); // genuinely fresh anchor; blank LastTrigger alone is not proof
  // A pre-existing instance spans the first deadline. No start at 300 or on exit at 350.
  assert.deepEqual(calendar(299, 2, () => 4, due => due, 350), [600, 900]);
  // Long-running oneshot spans two ticks. Neither parallel starts nor replay on exit.
  assert.deepEqual(calendar(299, 3, i => i === 0 ? 630 : 1), [300, 1200, 1500]);
  assert.deepEqual(calendar(299, 3, () => 2, due => Math.max(1180, due)),
    [1180, 1200, 1500]); // time asleep: one pending expiry on resume
});

// Fictional UTC seconds on one synchronized boot. This is a runbook model,
// not a systemd emulator, permission to arm, or a new sender-side gate.
type Snapshot = {
  now: number; sample: number | null; inactive: number | null;
  trigger: number | 'unset' | null; timer: string; service: string; result: string;
  sameBoot: boolean; clockStable: boolean; pending: boolean;
  latestRun: {id: string; started: number} | null;
  // Independent evidence linking a confirmed sample POST to its invocation.
  accepted: {run: string; observed: number} | 'ambiguous' | null;
};

function recentConfirmedRun(s: Snapshot) {
  const {now, sample, inactive, trigger, latestRun, accepted} = s;
  if (!s.sameBoot || !s.clockStable || s.pending || s.timer !== 'inactive' ||
      s.service !== 'inactive' || s.result !== 'success' || sample === null ||
      inactive === null || trigger === null) return false;
  if (!latestRun || !latestRun.id.trim() || !accepted || accepted === 'ambiguous' ||
      accepted.run !== latestRun.id || accepted.observed !== sample) return false;
  if (![latestRun.started, sample, inactive, now].every(t => Number.isSafeInteger(t) && t > 0) ||
      latestRun.started > sample || sample > inactive || inactive > now) return false;
  if (trigger !== 'unset' && (!Number.isSafeInteger(trigger) ||
      trigger <= 0 || trigger > sample)) return false;
  return now - sample >= 60;
}

function calendarWindow(s: Snapshot) {
  return recentConfirmedRun(s) && s.inactive !== null && next(s.inactive) - s.now > 60;
}

test('calendar transition: anchor is the service exit, even for an unset timer trigger', () => {
  const base: Snapshot = {now: 420, sample: 360, inactive: 370, trigger: 'unset',
    timer: 'inactive', service: 'inactive', result: 'success',
    sameBoot: true, clockStable: true, pending: false, latestRun: {id: 'run', started: 355},
    accepted: {run: 'run', observed: 360}};
  for (const trigger of ['unset', 355] as const) {
    for (const [now, fits] of [[419, false], [420, true], [539, true], [540, false],
      [599, false], [600, false], [620, false], [920, false]] as const) {
      assert.equal(calendarWindow({...base, trigger, now}), fits, 'decision at ' + now);
    }
  }
  // Exact grid exit: first eligible boundary is strictly AFTER exit.
  assert.ok(calendarWindow({...base, now: 660, sample: 600, inactive: 600,
    latestRun: {id: 'next', started: 599}, accepted: {run: 'next', observed: 600}}));
  for (const change of [
    {timer: 'active'}, {timer: 'failed'}, {service: 'activating'}, {service: 'failed'},
    {result: 'exit-code'},
    {sample: null}, {inactive: null}, {inactive: 0}, {trigger: null}, {trigger: 500},
    {sample: 371}, {inactive: 421}, {sameBoot: false}, {clockStable: false}, {pending: true},
  ]) assert.equal(calendarWindow({...base, ...change}), false);
});

test('calendar transition: an accepted sample must belong to the latest service run', () => {
  const base: Snapshot = {now: 380, sample: 364, inactive: 370, trigger: 362,
    timer: 'inactive', service: 'inactive', result: 'success', pending: false,
    sameBoot: true, clockStable: true, latestRun: {id: 'second', started: 362},
    accepted: {run: 'second', observed: 364}};
  // Regression: unit success is possible after an unconfirmed POST.
  assert.equal(calendarWindow({...base, sample: 60, trigger: 362, inactive: 370, now: 380}), false);
  assert.equal(calendarWindow(base), false); // only 16s since the confirmed sample
  assert.ok(calendarWindow({...base, now: 424})); // exactly 60s
  for (const trigger of [362, 'unset'] as const) {
    const ready = {...base, now: 424, trigger};
    assert.ok(calendarWindow(ready));
    for (const change of [
      {accepted: null}, {accepted: 'ambiguous' as const}, {latestRun: null},
      {accepted: {run: 'first', observed: 364}},
      {accepted: {run: 'second', observed: 363}}, {latestRun: {id: 'second', started: 365}},
    ]) assert.equal(calendarWindow({...ready, ...change}), false);
  }
  // Even a matching receipt cannot place a pre-trigger sample in this run.
  assert.equal(calendarWindow({...base, sample: 60, latestRun: {id: 'second', started: 55},
    accepted: {run: 'second', observed: 60}}), false);
});

test('relative rollback: waiting a full period does not separate two retained deadlines', () => {
  // One permitted trace with no additional delay, not a prediction of every
  // manager run. Timer start and service activation/deactivation have distinct anchors.
  const activated = 310, sample = 311, inactive = 318, rearm = 700;
  assert.ok(rearm - sample >= step && rearm - inactive >= step);
  for (const anchor of [activated, inactive]) { // VPS, ThinkPad respectively
    const retainedDue = anchor + step, startupDue = rearm + 15;
    assert.ok(retainedDue < rearm);
    const first = Math.max(rearm, retainedDue);
    assert.equal(startupDue - first, 15); // two serial short runs can violate 60s
  }
});

test('interrupted restore: a rename does not commit the loaded revision or freeze time', () => {
  // Synthetic repeat deadlines only (not the seven VM runs). After rename
  // and before reload, the old 5min bytes can be on disk while 6min is loaded.
  for (const lastEdge of [990, 1000]) { // service activation (VPS) / exit (ThinkPad)
    const due = {original: lastEdge + step, temporary: lastEdge + 360};
    const beforeRename = lastEdge + 299, afterInterruption = lastEdge + 301;
    assert.ok(beforeRename < due.original && beforeRename < due.temporary);
    const dueBy = (t: number, loaded: keyof typeof due) => due[loaded] <= t;
    assert.equal(dueBy(afterInterruption, 'temporary'), false); // no reload
    assert.equal(dueBy(afterInterruption, 'original'), true);   // external daemon-reload
    // Identical disk bytes and elapsed time; a file hash cannot tell which
    // deadline applies. A global reload can also adopt another timer's edits.
  }
});


// Read-only recovery rehearsal, not a migration program. The harness alone
// can change the two fake revisions or emit an observation. Journal writes,
// manager effects, callback completion and receipt recording are separate cuts.
type Rev = 'relative' | 'calendar';
type Swap = {from: Rev; to: Rev; id: string};
type View = {
  disk: Rev | null; loaded: Rev | null; peerClean: boolean | null;
  intent: string | null; boot: number | null; pendingJob: boolean | null;
  armed: boolean | null; receipt: string | null; finished: string | null;
  previous: Snapshot;
};
function inspectSwap(p: Swap, s: View) {
  if (!recentConfirmedRun(s.previous) || (p.to === 'calendar' && !calendarWindow(s.previous)))
    return 'unknown';
  if (s.intent !== p.id || s.boot !== 1 || s.peerClean !== true ||
      s.pendingJob !== false || s.armed === null || !s.disk || !s.loaded)
    return 'unknown';
  if (s.disk !== s.loaded) return 'mixed';
  if (s.disk === p.from && s.armed === false && !s.receipt && !s.finished)
    return 'original-pair'; // not evidence of a safe restart
  if (s.disk !== p.to) return 'unknown';
  // A consistent pair on disk and in memory does not prove the outcome of
  // activation, observation or delivery. Never issue a compensating send.
  if (s.armed && s.receipt === p.id && s.finished === p.id)
    return 'recorded-target';
  return 'incomplete';
}

test('VPS recovery: interrupt each cutover and rollback transition; never replay a send', () => {
  const previous: Snapshot = {now: 424, sample: 364, inactive: 370, trigger: 362,
    timer: 'inactive', service: 'inactive', result: 'success', pending: false,
    sameBoot: true, clockStable: true, latestRun: {id: 'prior', started: 362},
    accepted: {run: 'prior', observed: 364}};
  for (const p of [
    {from: 'relative', to: 'calendar', id: 'switch/1'},
    {from: 'calendar', to: 'relative', id: 'rollback/2'},
  ] as const) {
    const s: View = {disk: p.from, loaded: p.from, peerClean: true, intent: null,
      boot: 1, pendingJob: false, armed: false, receipt: null, finished: null, previous};
    // External witness is intentionally NOT visible to the restarted reader.
    const emitted: string[] = [];
    const emit = () => emitted.push(p.id);
    const steps: [string, () => void, ReturnType<typeof inspectSwap>][] = [
      ['before intent', () => {}, 'unknown'],
      ['intent only', () => { s.intent = p.id; }, 'original-pair'],
      ['rename', () => { s.disk = p.to; }, 'mixed'],
      ['manager adopts disk', () => { s.loaded = p.to; }, 'incomplete'],
      ['armed', () => { s.armed = true; }, 'incomplete'],
      ['fake send; no receipt yet', emit, 'incomplete'],
      ['receipt', () => { s.receipt = p.id; }, 'incomplete'],
      ['journal completion', () => { s.finished = p.id; }, 'recorded-target'],
    ];
    let beforeSend = '';
    for (const [i, [label, advance, expect]] of steps.entries()) {
      advance();
      const {disk, loaded, boot, pendingJob, armed, peerClean, ...journal} = s;
      const saved = JSON.stringify(journal);
      const reread = (): View => ({...JSON.parse(saved), disk, loaded, boot, pendingJob, armed, peerClean});
      const durable = JSON.stringify(reread());
      if (i === 4) beforeSend = durable;
      if (i === 5) assert.equal(durable, beforeSend); // two indistinguishable histories
      for (let restart = 0; restart < 2; restart++) {
        const observed = reread();
        assert.equal(inspectSwap(p, observed), expect, p.id + ': ' + label);
        assert.equal(JSON.stringify(observed), durable);
        assert.equal(emitted.length, i < 5 ? 0 : 1);
      }
      if (label === 'rename') {
        const afterExternalReload = {...reread(), loaded: p.to};
        assert.equal(inspectSwap(p, afterExternalReload), 'incomplete');
        assert.equal(inspectSwap(p, {...afterExternalReload, peerClean: null}), 'unknown');
        assert.equal(emitted.length, 0);
      }
    }
    // A policy "no receipt => replay" would call the same sender twice.
    const unsafe = JSON.parse(beforeSend) as View;
    if (!unsafe.receipt) emit();
    assert.deepEqual(emitted, [p.id, p.id]);
    for (const loss of [
      {disk: null}, {loaded: null}, {boot: null}, {boot: 2}, {intent: null},
      {intent: 'different operation'}, {peerClean: false}, {peerClean: null},
      {pendingJob: true}, {pendingJob: null}, {armed: null},
    ]) assert.equal(inspectSwap(p, {...s, ...loss}), 'unknown');
    for (const loss of [{accepted: null}, {latestRun: null}, {sameBoot: false},
      {clockStable: false}, {trigger: null}, {service: 'failed'}, {sample: 60}]) {
      assert.equal(inspectSwap(p, {...s, previous: {...previous, ...loss}}), 'unknown');
    }
    if (p.to === 'calendar') {
      assert.equal(inspectSwap(p, {...s, previous: {...previous, now: 540}}), 'unknown');
    }
    for (const loss of [{armed: false}, {receipt: null}, {receipt: 'previous'},
      {finished: null}, {finished: 'previous'}]) {
      assert.equal(inspectSwap(p, {...s, ...loss}), 'incomplete');
    }
    assert.equal(inspectSwap(p, {...s, loaded: p.from}), 'mixed');
    assert.equal(inspectSwap(p, {...s, disk: p.from}), 'mixed');
    // A manager-wide reload can adopt the candidate AND unrelated changes.
    assert.equal(inspectSwap(p, {...s, disk: p.to, loaded: p.to, peerClean: false}), 'unknown');
  }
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
