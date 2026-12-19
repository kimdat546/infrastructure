// Version 1 synthetic dashboard contract. Presentation only; no authorization.
type Status = 'available' | 'partial' | 'unavailable' | 'denied' | 'not_configured';
type Endpoint = 'ok' | 'denied' | 'unavailable';
export type DashboardDemo = {
  schema_version: 1; source: 'synthetic_demo'; as_of_utc: string;
  github: {status: Status; usage_endpoint: Endpoint; period: string; reported_net_amount: number | null; currency: null; remaining_compute_credit_usd: null};
  cloudflare: {status: Status; usage_endpoint: Endpoint; since_utc: string; until_exclusive_utc: string; returned_subscription_sum_usd: number | null};
  policy: {incremental_cash_target_usd: 0; actual_invoice_usd: null; quota_baseline_complete: false; new_jobs_allowed: false};
};
const record = (v: unknown): Record<string, unknown> => {
  if (!v || typeof v !== 'object' || Array.isArray(v)) throw Error('Invalid dashboard contract');
  return v as Record<string, unknown>;
};
const exact = (v: Record<string, unknown>, keys: string[]) => {
  if (Object.keys(v).length !== keys.length || !keys.every(k => Object.prototype.hasOwnProperty.call(v,k))) throw Error('Invalid dashboard contract fields');
};
const date = (v: unknown): string => {
  if (typeof v !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(v)) throw Error('Invalid UTC date');
  const t=Date.parse(v+'T00:00:00Z');
  if (!Number.isFinite(t) || new Date(t).toISOString().slice(0,10)!==v) throw Error('Invalid UTC date');
  return v;
};
const num = (v: unknown): number | null => {
  if (v===null) return null;
  if (typeof v!=='number' || !Number.isFinite(v) || Math.abs(v)>Number.MAX_SAFE_INTEGER) throw Error('Invalid amount');
  return v;
};
const status = (v: unknown): Status => {
  if (v==='available'||v==='partial'||v==='unavailable'||v==='denied'||v==='not_configured') return v;
  throw Error('Invalid status');
};
const endpoint = (v: unknown): Endpoint => {
  if (v==='ok'||v==='denied'||v==='unavailable') return v;
  throw Error('Invalid endpoint');
};
export function decodeDashboardDemo(input: unknown): DashboardDemo {
  const r=record(input); exact(r,['schema_version','source','as_of_utc','github','cloudflare','policy']);
  if(r.schema_version!==1||r.source!=='synthetic_demo') throw Error('Unsupported contract or source');
  const as_of_utc=date(r.as_of_utc), g=record(r.github), c=record(r.cloudflare), p=record(r.policy);
  exact(g,['status','usage_endpoint','period','reported_net_amount','currency','remaining_compute_credit_usd']);
  exact(c,['status','usage_endpoint','since_utc','until_exclusive_utc','returned_subscription_sum_usd']);
  exact(p,['incremental_cash_target_usd','actual_invoice_usd','quota_baseline_complete','new_jobs_allowed']);
  if(typeof g.period!=='string'||!/^\d{4}-(0[1-9]|1[0-2])$/.test(g.period)||g.period>as_of_utc.slice(0,7)||g.currency!==null||g.remaining_compute_credit_usd!==null) throw Error('Invalid GitHub evidence');
  const since=date(c.since_utc),until=date(c.until_exclusive_utc);
  const days=(Date.parse(until)-Date.parse(since))/86400000;
  if(days<1||days>31||until>as_of_utc) throw Error('Invalid Cloudflare window');
  if(p.incremental_cash_target_usd!==0||p.actual_invoice_usd!==null||p.quota_baseline_complete!==false||p.new_jobs_allowed!==false) throw Error('Unsupported policy');
  const gs=status(g.status),ge=endpoint(g.usage_endpoint),cs=status(c.status),ce=endpoint(c.usage_endpoint), net=num(g.reported_net_amount);
  if((gs==='available'&&(ge!=='ok'||net===null))||(gs!=='available'&&net!==null)||(cs==='available'&&ce!=='ok')) throw Error('Inconsistent provider evidence');
  return {schema_version:1,source:'synthetic_demo',as_of_utc,github:{status:gs,usage_endpoint:ge,period:g.period,reported_net_amount:net,currency:null,remaining_compute_credit_usd:null},cloudflare:{status:cs,usage_endpoint:ce,since_utc:since,until_exclusive_utc:until,returned_subscription_sum_usd:num(c.returned_subscription_sum_usd)},policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false}};
}
