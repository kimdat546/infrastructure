// Offline templates and accepted-second fixtures only: no launchctl, systemctl or sender.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';

const read = (p: string) => readFileSync(new URL('../' + p, import.meta.url), 'utf8');
const plist = read('deploy/mac/dev.hypercoding.infra-agent.plist');
const timer = read('deploy/vps/infra-vps.timer');
const expr = '*-*-* *:00/5:00 UTC';
const step = 300, day = 86400, end = 1_800_000_000;
const base = end - day - 3 * step;
const grid = (t: number) => (Math.floor(t / step) + 1) * step;
function replace(s: string, before: string, after: string) {
  assert.equal(s.split(before).length, 2);
  return s.replace(before, () => after);
}

test('Mac plist: one calendar, twelve local minute anchors; fixed label, argv and stdin', () => {
  const schedule = '<key>StartCalendarInterval</key>';
  const five = '<key>Minute</key><integer>5</integer>';
  const home = '/synthetic/fake user';
  const check = (input: string, rendered = false) => {
    const args = ['scripts/check_mac_calendar.ts', ...(rendered ? ['--rendered'] : [])];
    const run = spawnSync(process.execPath, args, {
      cwd: new URL('../', import.meta.url), env: {...process.env, HOME: home},
      input, encoding: 'utf8', timeout: 10_000,
    });
    assert.ifError(run.error);
    return run.status;
  };
  assert.equal(check(plist), 0);
  const rendered = plist.replaceAll('@ROOT@', home + '/Library/Application Support/infra-agent')
    .replaceAll('@LOG@', home + '/Library/Logs/infra-agent.log');
  assert.equal(check(rendered, true), 0);
  assert.equal(check(plist, true), 1);
  assert.equal(check(rendered.replace('/device.key', '/unused.key'), true), 1);
  const label = '<key>Label</key><string>dev.hypercoding.infra-agent</string>';
  for (const [from, to] of [
    [schedule, label + schedule], // identical top-level duplicate; never last-wins
    [five, '<key>Minute</key><integer>8</integer>' + five],
    ['</plist>', '</plist><dict></dict>'],
    [schedule, '<key>RunAtLoad</key><true/>' + schedule],
    [schedule, '<key>StartInterval</key><integer>300</integer>' + schedule],
    [schedule, '<key>KeepAlive</key><true/>' + schedule],
    [five, '<key>Minute</key><integer>0</integer>'],
    [five, five + '<key>Hour</key><integer>5</integer>'],
    [five, five + five], [five, '<key>Minute</key><true/>'],
    ['push</string>', 'sample</string>'], ['@ROOT@/device.key', '/dev/null'],
  ]) assert.equal(check(replace(plist, from, to)), 1);
});

function checkVps(text: string) {
  const pairs: string[] = [];
  let section = '';
  for (const line of text.split('\n').map(s => s.trim())) {
    if (!line || /^[#;]/.test(line)) continue;
    if (/^\[\w+\]$/.test(line)) section = line;
    else pairs.push(section + line);
  }
  const required = [
    '[Unit]Description=Sample VPS resource usage every five minutes',
    '[Timer]OnCalendar=' + expr, '[Timer]AccuracySec=1s', '[Timer]Persistent=no',
    '[Timer]RandomizedDelaySec=0', '[Timer]DeferReactivation=yes',
    '[Timer]Unit=infra-vps.service', '[Install]WantedBy=timers.target',
  ];
  assert.deepEqual(pairs.sort(), required.sort());
}

test('VPS has exactly one grid; version gate checks both running manager and parser', () => {
  checkVps(timer);
  for (const [from, to] of [
    ['[Timer]', '[Timer]\nOnActiveSec=15s'], ['[Timer]', '[Timer]\nOnUnitActiveSec=5min'],
    ['[Timer]', '[Timer]\nOnCalendar=hourly'], ['Persistent=no', 'Persistent=yes'],
    ['DeferReactivation=yes', ''], ['infra-vps.service', 'other.service'],
    ['RandomizedDelaySec=0', 'RandomizedDelaySec=60'],
  ]) assert.throws(() => checkVps(replace(timer, from, to)));
  // Exercise only the two pure version predicates, never execute the rendered installer.
  const stage = read('deploy/vps/stage.sh');
  const a = stage.indexOf('supported_release() {'), b = stage.indexOf('manager_version=$(');
  assert.ok(a > 0 && a < b && b < stage.indexOf('mkdir -m 0755 "$bin"'));
  const predicates = stage.slice(a, b) + '\ncompatible_versions "$1" "$2"';
  for (const [manager, parser, ok] of [
    ['257.13-1~deb13u1', 'systemd 257 (257.13)', true], ['258', 'systemd 259', true],
    ['257', 'systemd 257 (257.13-1~deb13u1)\n+PAM +AUDIT', true],
    ['257~rc1', 'systemd 257', false], ['257-devel', 'systemd 257', false],
    ['258.1-1~rc1', 'systemd 258', false], ['257', 'systemd 257-devel', false],
    ['257', 'systemd 257~rc1', false], ['257', 'systemd 257 (257~rc1)', false],
    ['257', 'systemd 258 (258.0-devel)', false], ['257', 'systemd 257 (unknown)', false],
    ['257', 'systemd 257 (256.14)', false], ['257', 'systemd 257 extra', false],
    ['255.4', 'systemd 257', false], ['257', 'systemd 255', false],
    ['', 'systemd 257', false], ['257oops', 'systemd 257', false], ['257', '?', false],
  ] as const) {
    const result = spawnSync('bash', ['-c', predicates, 'test', manager, parser]);
    assert.ifError(result.error);
    assert.equal(result.status, ok ? 0 : 1);
  }
});

test('real VPS calendar parser: midnight UTC, no service or systemd manager', t => {
  const value = timer.match(/^OnCalendar=(.+)$/m)?.[1];
  assert.equal(value, expr);
  const run = spawnSync('systemd-analyze', ['calendar', '--iterations=3',
    '--base-time=2026-12-21 23:59:59 UTC', value], {
    env: {PATH: process.env.PATH, LC_ALL: 'C', TZ: 'UTC'}, encoding: 'utf8', timeout: 10_000,
  });
  if (process.platform === 'darwin' && (run.error as NodeJS.ErrnoException)?.code === 'ENOENT') {
    return t.skip('NOT RUN: no systemd-analyze on this Mac');
  }
  assert.ifError(run.error);
  assert.equal(run.status, 0, run.stderr);
  const lines = [...run.stdout.matchAll(/(?:Next elapse|Iteration #\d+): \w+ ([\d-]+ [\d:]+ UTC)/g)];
  assert.deepEqual(lines.map(m => m[1]), ['2026-12-22 00:00:00 UTC',
    '2026-12-22 00:05:00 UTC', '2026-12-22 00:10:00 UTC']);
});

test('civil-time DST discontinuities are not a launchd delivery guarantee', () => {
  const local = new Intl.DateTimeFormat('en-GB', {timeZone: 'America/New_York',
    hourCycle: 'h23', hour: '2-digit', minute: '2-digit'});
  const hhmm = (times: string[]) => times.map(s => local.format(new Date(s)));
  assert.deepEqual(hhmm(['2026-03-08T06:55Z', '2026-03-08T07:00Z']), ['01:55', '03:00']);
  assert.deepEqual(hhmm(['2026-11-01T05:55Z', '2026-11-01T06:00Z']), ['01:55', '01:00']);
});

// Illustrative admission model for fresh, valid same-node observations. Not the receiver
// or a new sender throttle. Never enqueue/retry discarded times.
function accepted(times: number[]) {
  const out: number[] = [];
  for (const t of times) if (!out.length || t - out[out.length - 1] >= 60) out.push(t);
  return out;
}

test('cold start, overrun and delayed wake/restart near boundary: no priming or backfill', () => {
  assert.deepEqual([299, 300, 301].map(grid), [300, 600, 600]);
  // At a synthetic fresh login at second 617 the old RunAtLoad fires immediately
  // and StartInterval has a load-relative phase. No such start in the new plist.
  const login = 617;
  assert.deepEqual([login, login + step], [617, 917]);
  assert.deepEqual([grid(login), grid(grid(login))], [900, 1200]);
  // For a cold VPS timer the old +15s first due time likewise is not a grid event.
  assert.equal(login + 15, 632);
  // Model a oneshot spanning 600 and 900: rearm after completion, not per missed tick.
  assert.equal(grid(300 + 630), 1200);
  // Coalesced late wake or retained systemd stamp; next ordinary tick can be too close.
  assert.deepEqual(accepted([300, 1190, 1200, 1500]), [300, 1190, 1500]);
  assert.deepEqual(accepted([300, 359, 360]), [300, 360]);
});

const ddl = read('apps/telemetry/history.sql');
const m6 = read('crates/infra-finops-json/src/placement_window.sql');
function sweep(times: number[], check: (phase: number, n: number, slots: number, gap: number) => void) {
  const db = new DatabaseSync(':memory:');
  try {
    db.exec(ddl);
    const add = db.prepare('INSERT INTO machine_metrics(node,observed) VALUES(?,?)');
    const sql = db.prepare(replace(m6, "unixepoch('now')", 'CAST(? AS INTEGER)'));
    const samples = accepted(times);
    let i = 0;
    for (let phase = 0; phase < step; phase++) {
      const cutoff = end + phase;
      while (i < samples.length && samples[i] <= cutoff) {
        for (const node of ['mac', 'vps']) add.run(node, samples[i]);
        i++;
      }
      const rows = sql.all(cutoff).filter(row => ['mac','vps'].includes(String(row.node)));
      assert.equal(rows.length, 2);
      for (const r of rows) {
        assert.equal(r.n, r.distinct_n);
        assert.equal(r.has_future, 0);
        check(phase, Number(r.n), Number(r.slots_5m), Number(r.max_gap_s));
      }
    }
  } finally { db.close(); }
}

test('real M6 query: 300 cutoffs per node, relative drift vs fixed grid, jitter and loss', () => {
  const ticks = Array.from({length: 295}, (_, i) => base + i * step);
  // A possible accumulating 1s dispatch slip from each prior activation, NOT a
  // measured Mac/VPS trace. A relative repeat with no slip can also be exact.
  const counts = new Set<number>();
  sweep(ticks.map((t,i) => t+i), (_, n, slots, gap) => {
    counts.add(n); assert.equal(slots, n); assert.equal(gap, 301);
  });
  assert.deepEqual([...counts].sort(), [287, 288]);
  sweep(ticks.map(t => t+1), (_, n, slots, gap) => assert.deepEqual([n, slots, gap], [288,288,300]));
  sweep(ticks.map((t,i) => t+((i%2)*7)), (phase, n, slots, gap) => {
    assert.deepEqual([n, slots, gap], [288,phase < 7 ? 144 : 288,307]);
  });
  sweep(ticks.filter(t => t !== end-3600), (_, n, slots, gap) => {
    assert.deepEqual([n, slots, gap], [287,287,600]);
  });
});
