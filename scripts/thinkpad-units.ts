// Contract for the flat, checked-in ThinkPad kit only. Not a general systemd parser:
// unfamiliar sections, assignments and continuations need explicit review.
import assert from 'node:assert/strict';

export const timerName = 'infra-pilot.timer', serviceName = 'infra-pilot.service';

export function checkKit(entries: {name: string, isFile(): boolean}[]) {
  // No alternate units, aliases, drop-ins or *.wants/ links in this flat kit.
  const units: string[] = [];
  for (const entry of entries) {
    assert.ok(entry.isFile(), 'expected regular files in the flat pilot kit');
    if (/\.(?:service|timer|path|socket|target|slice|scope|device|mount|automount|swap)$/.test(entry.name)) {
      units.push(entry.name);
    }
  }
  assert.deepEqual(units.sort(), [serviceName, timerName]);
}

function contract(source: string, required: Record<string, string>, optional: string[]) {
  const seen = new Map<string, string>();
  const allowed = new Set([...Object.keys(required), ...optional]);
  const headers = new Set([...allowed].map(key => key.split('.')[0]));
  const sections = new Set<string>();
  let section = '';
  for (const raw of source.split('\n')) {
    const line = raw.trim();
    if (!line || /^[#;]/.test(line)) continue;
    const header = /^\[([a-zA-Z]+)\]$/.exec(line);
    if (header) {
      section = header[1];
      assert.ok(headers.has(section) && !sections.has(section), 'unexpected/repeated section');
      sections.add(section);
      continue;
    }
    const setting = /^([A-Za-z]+)\s*=(.*)$/.exec(line);
    assert.ok(setting && !line.endsWith('\\'), 'expected one literal assignment');
    const key = section + '.' + setting[1];
    assert.ok(allowed.has(key) && !seen.has(key), 'unexpected/repeated directive: ' + key);
    seen.set(key, setting[2].trim());
  }
  for (const [key, value] of Object.entries(required)) {
    assert.equal(seen.get(key), value, 'missing/changed directive: ' + key);
  }
}

export const expression = '*-*-* *:00/5:00 UTC';
export function checkPair(timer: string, service: string) {
  const guard = '/etc/infra-pilot/enrolled';
  contract(timer, {
    'Unit.ConditionPathExists': guard, 'Timer.OnCalendar': expression,
    'Timer.AccuracySec': '1s', 'Timer.DeferReactivation': 'yes',
    'Timer.RandomizedDelaySec': '0', 'Timer.Persistent': 'no',
    'Timer.Unit': serviceName, 'Install.WantedBy': 'timers.target',
  }, ['Unit.Description']);
  contract(service, {
    'Unit.ConditionPathExists': guard, 'Unit.After': 'network-online.target',
    'Service.Type': 'oneshot', 'Service.TimeoutStartSec': '120',
    'Service.ExecStart': '/usr/bin/flock -n /var/lib/infra-pilot/tick.lock /opt/infra-pilot/infra-updater tick',
  }, ['Unit.Description', ...[
    'DynamicUser', 'User', 'StateDirectory', 'StateDirectoryMode', 'LoadCredential', 'UMask',
    'Nice', 'CPUQuota', 'MemoryMax', 'TasksMax', 'LimitCORE', 'NoNewPrivileges', 'PrivateDevices',
    'PrivateTmp', 'ProtectSystem', 'ProtectHome', 'ProtectKernelTunables', 'ProtectKernelModules',
    'ProtectControlGroups', 'ProtectClock', 'ProtectHostname', 'RestrictAddressFamilies',
    'RestrictSUIDSGID', 'RestrictNamespaces', 'LockPersonality', 'MemoryDenyWriteExecute',
    'CapabilityBoundingSet', 'InaccessiblePaths',
  ].map(key => 'Service.' + key)]);
}
