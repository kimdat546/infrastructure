// Presentation boundary. Only an owner-gated server may bind an account and month
// to an Access session. Browser input and provider JSON are not authorization.
type Rec = Record<string, unknown>;
function fields(value: unknown, keys: string[]): value is Rec {
  return !!value && typeof value === 'object' && !Array.isArray(value)
    && Object.keys(value).length === keys.length && keys.every(k => Object.prototype.hasOwnProperty.call(value, k));
}
const login = (s: unknown): s is string => typeof s === 'string'
  && /^(?!.*--)[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?$/i.test(s);
const month = (s: unknown): s is string => typeof s === 'string' && /^\d{4}-(0[1-9]|1[0-2])$/.test(s);
const timestamp = (s: unknown): s is string =>
  typeof s === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(s)
  && Number.isFinite(Date.parse(s)) && new Date(s).toISOString() === s;
// Represent a nonnegative JSON number as coefficient × 10^exponent. Comparing
// normal forms prevents binary64 parsing from turning 1e-999 into a real zero.
function decimalToken(raw:string):string|null {
  if(raw.length>128)return null;
  const m=/^(\d+)(?:\.(\d+))?(?:e([+-]?\d+))?$/i.exec(raw);
  if(!m)return null;
  const fraction=m[2]||'', digits=(m[1]+fraction).replace(/^0+/, '');
  if(!digits)return '0';
  const coefficient=digits.replace(/0+$/, '');
  const exponent=Number(m[3]||0)-fraction.length+digits.length-coefficient.length;
  return exponent >= -18 && exponent <= 15 ? coefficient+'e'+exponent : null;
}
const numeric = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)
  && v >= 0 && v <= Number.MAX_SAFE_INTEGER && decimalToken(String(v)) !== null;
const label = (v: unknown): v is string => typeof v === 'string' && v.trim() === v && v.length > 0
  && v.length <= 200 && !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(v);
const moneyKeys = ['gross_amount', 'discount_amount', 'net_amount'] as const;
const decimal = new Intl.NumberFormat('en-US',{maximumFractionDigits:18});
export function displayNumber(n:number): string {
  const shown = decimal.format(n);
  return Number(shown.replace(/,/g,'')) === n ? shown : String(n);
}
export type Amounts = {gross_amount:number; discount_amount:number; net_amount:number};
export type Group = Amounts & {product:string; sku:string; unit_type:string; quantity:number};
export type MonthlySummary = Amounts & {
  schema_version:1; source:'github_usage_summary'; scope:'personal_account';
  account:string; period:string; collected_at:string; groups:Group[]; currency:null; amounts_reconcile:boolean;
};
const reasons=['denied','invalid_summary','timeout','provider_unavailable','not_configured','month_changed'] as const;
export type BillingReason=typeof reasons[number];
export const isBillingReason=(r:unknown):r is BillingReason=>reasons.some(v=>v===r);
export type BillingView = {state:'not_connected'} | {state:'unavailable';reason?:BillingReason} |
  {state:'ready'; summary:MonthlySummary; stale:boolean; expiresAt:number};

function validSummary(raw: unknown, account:string, period:string, now:number): raw is MonthlySummary {
  if (!fields(raw, ['schema_version','source','scope','account','period','collected_at','groups','currency','amounts_reconcile',...moneyKeys])
    || raw.schema_version !== 1 || raw.source !== 'github_usage_summary' || raw.scope !== 'personal_account'
    || !login(raw.account) || raw.account.toLowerCase() !== account.toLowerCase() || raw.period !== period
    || !timestamp(raw.collected_at) || Date.parse(raw.collected_at) > now || period > raw.collected_at.slice(0,7)
    || typeof raw.amounts_reconcile !== 'boolean' || raw.currency !== null || !moneyKeys.every(k => numeric(raw[k])) || !Array.isArray(raw.groups)
    || !raw.groups.length || raw.groups.length > 256) return false;
  const seen = new Set<string>();
  for (const g of raw.groups) {
    if (!fields(g,['product','sku','unit_type','quantity',...moneyKeys])
      || ![g.product,g.sku,g.unit_type].every(label) || !numeric(g.quantity)
      || !moneyKeys.every(k => numeric(g[k]))) return false;
    const key = JSON.stringify([g.product,g.sku,g.unit_type]);
    if (seen.has(key)) return false;
    seen.add(key);
  }
  const groups = raw.groups as Group[];
  // Totals are server evidence; never display a client-calculated net. Check
  // that serialization/round-off can explain discrepancies, and never accept
  // a reported zero for a positive group sum (even sub-cent amounts).
  return moneyKeys.every(k => {
    const sum = groups.reduce((n,g) => n + g[k], 0), total = raw[k] as number;
    return (sum === 0 || total === 0) ? sum === total
      : Math.abs(sum-total) <= Number.EPSILON * (groups.length+2) * Math.max(sum,total);
  });
}

export function billingView(value:unknown, now:number): BillingView {
  if (fields(value,['reason']) && isBillingReason(value.reason))return {state:'unavailable',reason:value.reason};
  if (!fields(value,['expected_account','expected_period','expires_at_unix','verified_monthly_summary']))
    return {state:'unavailable'};
  const exp = value.expires_at_unix;
  if (typeof exp !== 'number' || !Number.isSafeInteger(exp) || exp*1000 <= now || exp*1000 > now+900_000)
    return {state:'unavailable'};
  if (!login(value.expected_account) || !month(value.expected_period)
    || !validSummary(value.verified_monthly_summary, value.expected_account, value.expected_period, now))
    return {state:'unavailable'};
  return {state:'ready', summary:value.verified_monthly_summary, expiresAt:exp*1000,
    stale:now-Date.parse(value.verified_monthly_summary.collected_at) >= 86_400_000};
}

// Read at most the advertised/actual byte limit, not an unbounded r.text().
async function readJson(r:Response, max:number):Promise<unknown> {
  if (Number(r.headers.get('content-length')) > max || !r.body) throw Error('Invalid API evidence');
  const reader = r.body.getReader(), decoder = new TextDecoder('utf-8',{fatal:true});
  let bytes=0, text='';
  try {
    for (;;) {
      const {done,value} = await reader.read();
      if (done) break;
      bytes += value.byteLength;
      if (bytes > max) throw Error('Invalid API evidence');
      text += decoder.decode(value,{stream:true});
    }
    return JSON.parse(text + decoder.decode(),(key:string,v:unknown,ctx?:{source?:string})=>{
      if (typeof v==='number' && (key==='quantity' || key==='gross_amount' || key==='discount_amount' || key==='net_amount')) {
        const actual=typeof ctx?.source==='string' ? decimalToken(ctx.source) : null;
        // An old engine without JSON.parse source text may still show legacy
        // inventory; monthly evidence is unavailable rather than rounded.
        if(actual===null || actual!==decimalToken(String(v)))return null;
      }
      return v;
    });
  } catch (e) {
    await reader.cancel().catch(() => {});
    throw e;
  } finally { reader.releaseLock(); }
}

export class DashboardHttpError extends Error {
  readonly retryable: boolean;
  constructor(response: Response) {
    super('API unavailable');
    this.retryable = [502, 503, 504].includes(response.status) && !response.headers.has('retry-after');
  }
}

// Same scoped endpoint, one read per attempt. Never fetch a second endpoint.
// Only an explicit FinOps negotiation can carry the owner-scoped monthly view.
export async function privateView<T>(finops:boolean, signal:AbortSignal, inventory:(v:unknown)=>T,
    fetcher:typeof fetch=fetch, clock:()=>number=Date.now):Promise<{snapshot:T;billing:BillingView}> {
  const headers = new Headers({accept:'application/vnd.infra.inventory.v6+json'});
  if (finops) headers.set('X-Infra-View','finops-v1');
  const r = await fetcher('/api/v1/dashboard',{headers,credentials:'same-origin',cache:'no-store',redirect:'error',signal});
  if (r.status === 401 || r.status === 403) throw Error('Access denied');
  if (r.redirected) throw Error('Access denied');
  if (!r.ok) throw new DashboardHttpError(r);
  if (r.headers.get('content-type')?.split(';')[0].trim().toLowerCase() !== 'application/json')
    throw Error('Invalid API evidence');
  const input = await readJson(r,finops ? 1_048_576 : 32_768);
  if (finops && fields(input,['inventory','github_billing_view'])) {
    if (!r.headers.get('cache-control')?.split(',').some(v => v.trim().toLowerCase() === 'no-store'))
      throw Error('Invalid API evidence');
    return {snapshot:inventory(input.inventory),billing:billingView(input.github_billing_view,clock())};
  }
  return {snapshot:inventory(input),billing:{state:'not_connected'}};
}
