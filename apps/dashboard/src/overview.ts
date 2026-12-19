// Presentation-only projection of a dated inventory report; never a policy engine.
type Row = { label: string; value: string; evidence: string };
export type Overview = { date: string; resources: Row[]; finances: Row[]; notes: string[] };
const object = (x: unknown, path: string): Record<string, unknown> => {
  if (typeof x !== 'object' || x === null || Array.isArray(x)) throw new Error(`Invalid ${path}`);
  return x as Record<string, unknown>;
};
const text = (x: unknown, path: string): string => {
  if (typeof x !== 'string' || !x.trim()) throw new Error(`Invalid ${path}`);
  return x;
};
const date = (x: unknown, path: string): string => {
  const s = text(x, path);
  if (!/^\d{4}-\d{2}-\d{2}( \d{2}:\d{2})?$/.test(s)) throw new Error(`Invalid ${path}`);
  const iso = s.slice(0, 10);
  const t = Date.parse(`${iso}T00:00:00Z`);
  if (!Number.isFinite(t) || new Date(t).toISOString().slice(0, 10) !== iso ||
      (s.length > 10 && (Number(s.slice(11, 13)) > 23 || Number(s.slice(14, 16)) > 59))) throw new Error(`Invalid ${path}`);
  return s;
};
const money = (x: unknown, path: string): string => {
  if (x === null) return 'Unknown';
  if (typeof x !== 'number' || !Number.isFinite(x) || x < 0 || x > Number.MAX_SAFE_INTEGER) throw new Error(`Invalid ${path}`);
  return new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 8 }).format(x);
};
const count = (x: unknown, path: string): string => {
  if (!Array.isArray(x) || x.some(v => typeof v !== 'string' || !v.trim()) || new Set(x).size !== x.length) throw new Error(`Invalid ${path}`);
  return String(x.length);
};
const http = (x: unknown, path: string): string => {
  if (typeof x !== 'number' || !Number.isInteger(x) || x < 100 || x > 599) throw new Error(`Invalid ${path}`);
  return `HTTP ${x}`;
};
export function projectSnapshot(input: unknown): Overview {
  const root = object(input, 'report');
  const observedDate = date(root.as_of_ict, 'as_of_ict');
  const cf = object(root.cloudflare, 'cloudflare');
  const observed = object(cf.observed, 'cloudflare.observed');
  const vercel = object(root.vercel, 'vercel');
  const github = object(root.github, 'github');
  const docker = object(root.docker, 'docker');
  const policy = object(root.policy, 'policy');
  const ghOld = object(github.historical_snapshot, 'github.historical_snapshot');
  const dockerOld = object(docker.historical_snapshot, 'docker.historical_snapshot');
  const resources = (['workers', 'd1', 'r2', 'zones', 'pages'] as const).map(key => ({
    label: `Cloudflare ${key}`, value: count(observed[key], key), evidence: `Listed via API · ${observedDate} ICT`,
  }));
  resources.push({ label: 'Vercel projects', value: count(vercel.projects, 'projects'), evidence: `Listed via API · ${observedDate} ICT` });
  const finances: Row[] = [
    { label: 'Incremental cash target', value: money(policy.incremental_cash_target_usd, 'target'), evidence: 'Policy target, not actual spend' },
    { label: 'Actual incremental cash cost', value: money(policy.actual_incremental_cash_cost_usd, 'actual cost'), evidence: 'Report value, not live billing' },
    { label: 'Cloudflare returned subscription prices', value: money(observed.returned_subscription_sum_usd, 'subscriptions'), evidence: 'Not invoice or usage charges' },
    { label: 'Cloudflare actual invoice', value: money(cf.actual_invoice_usd, 'Cloudflare invoice'), evidence: 'Report value, not live billing' },
    { label: 'Vercel actual invoice', value: money(vercel.actual_invoice_usd, 'Vercel invoice'), evidence: 'Report value, not live billing' },
    { label: 'GitHub current compute credit', value: money(github.current_remaining_compute_usd, 'GitHub current credit'), evidence: 'As of report date, not live' },
    { label: 'GitHub historical compute credit', value: money(ghOld.remaining_compute_usd, 'GitHub historical credit'), evidence: `Owner snapshot · ${date(ghOld.as_of_ict, 'GitHub date')} ICT` },
    { label: 'Docker current eligible credit', value: money(docker.current_eligible_credit_usd, 'Docker current credit'), evidence: 'As of report date, not live' },
    { label: 'Docker historical available credit', value: money(dockerOld.available_credit_usd, 'Docker historical credit'), evidence: `Owner snapshot · ${date(dockerOld.as_of_ict, 'Docker date')} ICT` },
  ];
  return { date: observedDate, resources, finances, notes: [
    `Cloudflare usage: ${http(object(cf.usage_probe, 'usage_probe').http, 'usage HTTP')}`,
    `Vercel billing: ${http(object(vercel.billing_probe, 'billing_probe').http, 'billing HTTP')}`,
    'Snapshot only. No live status, execution, deployment or authorization controls.',
  ] };
}
const escape = (s: string): string => s.replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
export function renderOverview(view: Overview): string {
  const table = (heading: string, rows: Row[]) => `<section><h2>${escape(heading)}</h2><div class="scroll"><table><caption>${escape(heading)} — dated evidence</caption><thead><tr><th scope="col">Metric</th><th scope="col">Value</th><th scope="col">Evidence</th></tr></thead><tbody>${rows.map(r => `<tr><th scope="row">${escape(r.label)}</th><td class="value">${escape(r.value)}</td><td>${escape(r.evidence)}</td></tr>`).join('')}</tbody></table></div></section>`;
  return `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Infrastructure snapshot</title><style>
:root{color-scheme:light dark;--canvas:#E2E4D8;--surface:#F7F6EE;--border:#77796b;--text:#242720;--accent:#EBA332} @media(prefers-color-scheme:dark){:root{--canvas:#1D201D;--surface:#292C27;--border:#858a7d;--text:#EAEADE}} *{box-sizing:border-box} body{margin:0;background:var(--canvas);color:var(--text);font:15px/1.5 system-ui,sans-serif} main{max-width:1100px;margin:auto;padding:24px} header{border-bottom:3px solid var(--border);padding-bottom:12px} h1{font-size:24px;margin:0} h2{font-size:18px} p{margin:8px 0} .tag{display:inline-block;background:var(--accent);color:#242720;border:1px solid #75521d;padding:2px 8px;border-radius:4px;font-weight:600} section{margin:20px 0} .scroll{overflow:auto;border:1px solid var(--border);border-radius:6px;background:var(--surface)} table{border-collapse:collapse;width:100%;min-width:560px;text-align:left} caption{text-align:left;padding:8px 12px;font-weight:600} th,td{padding:8px 12px;border-top:1px solid var(--border);vertical-align:top} .value{font-family:ui-monospace,monospace;white-space:nowrap} @media(max-width:600px){main{padding:12px}}
</style><main><header><span class="tag">READ ONLY · SNAPSHOT</span><h1>Infrastructure overview</h1><p>Report date: ${escape(view.date)} ICT — not live telemetry</p></header>${table('Inventory', view.resources)}${table('FinOps', view.finances)}<section><h2>Coverage and limitations</h2><ul>${view.notes.map(n => `<li>${escape(n)}</li>`).join('')}</ul></section></main></html>`;
}
