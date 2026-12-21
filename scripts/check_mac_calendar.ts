// Offline QA only. Recognize this repo's small XML plist subset, not general XML.
// No DTD resolution, entities or external parser; native Mac QA also runs plutil.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const header = '<?xml version="1.0" encoding="UTF-8"?>\n' +
  '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">';
type Plist = string | number | boolean | Plist[] | { [key: string]: Plist };

function parse(xml: string): Plist {
  assert.ok(xml.length <= 32_768 && xml.startsWith(header));
  // Match at the current offset only. Unknown markup, malformed nesting, extra
  // roots, duplicate keys (including nested ones) and unsupported atoms fail.
  const lex = /[ \t\r\n]+|<!--(?:[^-]|-(?!-))*-->|<(key|string|integer)>([^<&]*)<\/\1>|<\/?(?:dict|array)>|<(?:true|false)\/>|<plist version="1\.0">|<\/plist>/gy;
  const tokens: string[] = [];
  let pos = header.length;
  while (pos < xml.length) {
    lex.lastIndex = pos;
    const m = lex.exec(xml);
    assert.ok(m, 'unexpected plist markup');
    pos = lex.lastIndex;
    if (!/^[ \t\r\n]|^<!--/.test(m[0])) tokens.push(m[0]);
  }
  let i = 0;
  function take(s: string) { assert.equal(tokens[i++], s); }
  function scalar(s: string, tag: string) {
    assert.ok(s?.startsWith('<' + tag + '>') && s.endsWith('</' + tag + '>'));
    return s.slice(tag.length + 2, -tag.length - 3);
  }
  function item(): Plist {
    const t = tokens[i++];
    if (t === '<dict>') {
      const entries = new Map<string, Plist>();
      while (tokens[i] !== '</dict>') {
        const k = scalar(tokens[i++], 'key');
        assert.ok(!entries.has(k), 'duplicate plist key');
        entries.set(k, item());
      }
      take('</dict>'); return Object.fromEntries(entries);
    }
    if (t === '<array>') {
      const a: Plist[] = [];
      while (tokens[i] !== '</array>') a.push(item());
      take('</array>'); return a;
    }
    if (t === '<true/>') return true;
    if (t === '<false/>') return false;
    if (t?.startsWith('<integer>')) {
      const n = scalar(t, 'integer');
      assert.match(n, /^(?:0|-?[1-9]\d*)$/);
      const v = Number(n);
      assert.ok(Number.isSafeInteger(v)); return v;
    }
    return scalar(t, 'string');
  }
  take('<plist version="1.0">');
  const value = item();
  take('</plist>'); assert.equal(i, tokens.length);
  return value;
}

try {
  const args = process.argv.slice(2);
  const rendered = args.length === 1 && args[0] === '--rendered';
  assert.ok(args.length === 0 || rendered);
  const home = process.env.HOME;
  assert.ok(!rendered || home?.startsWith('/'));
  const root = rendered ? join(home!, 'Library/Application Support/infra-agent') : '@ROOT@';
  const log = rendered ? join(home!, 'Library/Logs/infra-agent.log') : '@LOG@';
  const job = parse(readFileSync(0, 'utf8'));
  assert.ok(job && typeof job === 'object' && !Array.isArray(job));
  const { StartCalendarInterval: calendar, ...properties } = job;
  assert.deepEqual(properties, {
    Label: 'dev.hypercoding.infra-agent', ProgramArguments: [root + '/infra-agent', 'push', 'mac'],
    EnvironmentVariables: {
      INFRA_TELEMETRY_URL: 'https://telemetry.hypercoding.dev/v1/samples',
    },
    StandardInPath: root + '/device.key', StandardOutPath: '/dev/null', StandardErrorPath: log,
    ProcessType: 'Background', LowPriorityIO: true, Nice: 10, ExitTimeOut: 20,
  });
  assert.ok(Array.isArray(calendar));
  const minutes = calendar.map(entry => {
    assert.ok(entry && typeof entry === 'object' && !Array.isArray(entry));
    assert.deepEqual(Object.keys(entry), ['Minute']);
    const n = entry.Minute;
    assert.ok(typeof n === 'number'); return n;
  });
  assert.deepEqual(minutes.sort((a, b) => a - b), Array.from({length: 12}, (_, i) => 5 * i));
} catch {
  console.error('invalid Mac telemetry calendar/contract');
  process.exitCode = 1;
}
