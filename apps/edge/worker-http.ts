// Dashboard router: authorize before provider reads; only the owner-negotiated FinOps view uses billing.
import {billingView,isBillingReason,type BillingReason,type MonthlySummary} from '../dashboard/src/lib/github-billing';
import {decode,type Compared} from '../dashboard/src/lib/private-api';

export interface AccessEnv { ISSUER:string; AUDIENCE:string; OWNER:string }
// [mime, body] for text; [mime, base64 body, 'base64'] for binary files such as PNG icons.
export type AssetMap = Record<string, [string, string] | [string, string, 'base64']>;
// Static responses: header CSP adds frame-ancestors (not allowed in the meta policy). HTML also
// allows the same-origin manifest and service worker; the SvelteKit meta CSP covers the rest.
const assetCsp="frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'";
const htmlCsp=assetCsp+"; worker-src 'self'; manifest-src 'self'";
// The service worker's own policy governs its fetch() calls: same-origin only.
const workerCsp="default-src 'none'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'";
export function assetResponse(path:string,[mime,body,encoding]:AssetMap[string]):Response {
  const headers:Record<string,string>={...common,'content-type':mime,
    'content-security-policy':path==='/service-worker.js'?workerCsp:mime.startsWith('text/html')?htmlCsp:assetCsp};
  // Revalidate the worker script on every update check so a release is picked up promptly.
  if (path==='/service-worker.js') headers['cache-control']='private, no-cache';
  const bytes=encoding==='base64'?Uint8Array.from(atob(body),c=>c.charCodeAt(0)):body;
  return new Response(bytes,{headers});
}
const maxInventoryBytes=32_768;
const v6 = 'application/vnd.infra.inventory.v6+json';
type KeyMap = Map<string, CryptoKey>;
const origin = 'https://infra.hypercoding.dev';
const decoder = new TextDecoder('utf-8', {fatal:true});
const algorithm = { name:'RSASSA-PKCS1-v1_5', hash:'SHA-256' };
// Dashboard reads only. The Access application's 1 month preset was verified
// as session_duration = 730h on 2026-12-20 (PRIVATE_DASHBOARD.md).
// Bound the signed exp - iat exactly, without extending the issuer's expiry.
export const MAX_ACCESS_LIFETIME_SECONDS=730*60*60;
// Sensitive actions (future writes such as M3 dispatch or deploy) additionally
// require an Access token issued no more than 5 minutes ago. See requireFreshAuth.
export const FRESH_AUTH_MAX_AGE_SECONDS=300;
// A billing view lease stays capped at 15 minutes, independent of session length.
const maxBillingLeaseSeconds=900;
export const common = {
  'cache-control':'private, no-store',
  'referrer-policy':'no-referrer',
  'x-frame-options':'DENY',
  'x-content-type-options':'nosniff',
  'content-security-policy':"default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
};
export function deny(status: number) {
  return new Response('{"error":"request_denied"}', {status, headers:{...common,'content-type':'application/json'}});
}
function bytes(input:string) {
  if (typeof input !== 'string' || !/^[a-zA-Z0-9_-]+$/.test(input)) throw Error();
  const raw=atob(input.replace(/-/g,'+').replace(/_/g,'/'));
  if (btoa(raw).replace(/=+$/,'').replace(/\+/g,'-').replace(/\//g,'_')!==input) throw Error();
  return Uint8Array.from(raw, x=>x.charCodeAt(0));
}
function object(input:string) {
  const value=JSON.parse(decoder.decode(bytes(input)));
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error();
  return value;
}
function validId(v:unknown): v is string {
  return typeof v==='string' && /^[a-zA-Z0-9_.-]{1,256}$/.test(v);
}

// Cache only imported public keys. Never share a request, stream or pending I/O.
let cache: {issuer:string; loaded:number; keys:KeyMap} | undefined;
async function loadKeys(issuer:string): Promise<KeyMap> {
  const now=Date.now();
  if (cache && cache.issuer===issuer && now>=cache.loaded && now-cache.loaded<300_000) return cache.keys;
  const controller=new AbortController();
  const timeout=setTimeout(()=>controller.abort(),5000);
  try {
    const response=await fetch(issuer+'/cdn-cgi/access/certs',{
      redirect:'manual',signal:controller.signal,headers:{accept:'application/json'},cache:'no-store'
    });
    if (response.status!==200 || response.redirected || !response.body) throw Error();
    const stream=response.body.getReader();
    const buffer=new Uint8Array(65536);
    let size=0;
    for (;;) {
      const part=await stream.read();
      if (part.done) break;
      if (size+part.value.length>buffer.length) { await stream.cancel(); throw Error(); }
      buffer.set(part.value,size);
      size+=part.value.length;
    }
    const {keys}=JSON.parse(decoder.decode(buffer.subarray(0,size)));
    if (!Array.isArray(keys) || keys.length<1 || keys.length>16) throw Error();
    const result:KeyMap=new Map();
    for (const key of keys) {
      if (!validId(key.kid) || result.has(key.kid) || key.kty!=='RSA' || key.alg!=='RS256' ||
          key.use!=='sig' || key.e!=='AQAB' || typeof key.n!=='string' || key.n.length>1024 ||
          ['d','p','q','dp','dq','qi','oth','k'].some(k=>k in key)) throw Error();
      const n=bytes(key.n);
      if (n.length<256 || n[0]===0 || !(n[n.length-1]&1)) throw Error();
      const pub=await crypto.subtle.importKey('jwk',key,algorithm,false,['verify']);
      if ((pub.algorithm as RsaHashedKeyAlgorithm).modulusLength<2048) throw Error();
      result.set(key.kid,pub);
    }
    cache={issuer,loaded:now,keys:result};
    return result;
  } finally { clearTimeout(timeout); }
}

export type Grant = {owner:string; issuedAtUnix:number; expiresAtUnix:number};

// Authorization can expire while a private read is pending. Check again
// before returning its bytes, including the legacy inventory-only routes.
function withinGrant(response:Response,grant:Grant):Response {
  if (Date.now()<grant.expiresAtUnix*1000) return response;
  void response.body?.cancel().catch(()=>{});
  return deny(401);
}

async function authorize(request:Request,env:AccessEnv):Promise<Grant|401|503> {
  if (!/^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.cloudflareaccess\.com$/.test(env.ISSUER)
      || !/^[a-f0-9]{64}$/.test(env.AUDIENCE) || !/^[^\s@]+@[^\s@]+$/.test(env.OWNER)) return 503;
  const token=request.headers.get('cf-access-jwt-assertion');
  if (!token || token.length>16384 || token.includes(',')) return 401;
  const parts=token.split('.');
  if (parts.length!==3) return 401;
  let header,signature;
  try {
    header=object(parts[0]);
    signature=bytes(parts[2]);
    if (!validId(header.kid) || header.alg!=='RS256' || ('typ' in header && header.typ!=='JWT') ||
        Object.keys(header).some(k=>!['alg','typ','kid'].includes(k))) return 401;
  } catch { return 401; }
  const key=(await loadKeys(env.ISSUER)).get(header.kid);
  if (!key) return 401;
  const input=new TextEncoder().encode(parts[0]+'.'+parts[1]);
  if (!await crypto.subtle.verify(algorithm,key,signature,input)) return 401;
  try {
    const p=object(parts[1]);
    const now=Math.floor(Date.now()/1000);
    if (p.iss!==env.ISSUER || p.email!==env.OWNER || !validId(p.sub) || p.type!=='app' ||
        'common_name' in p || !Array.isArray(p.aud) || p.aud.length!==1 || p.aud[0]!==env.AUDIENCE ||
        ![p.iat,p.exp,p.nbf].every(v=>Number.isSafeInteger(v) && v>0) ||
        p.iat>now || p.nbf>now || p.exp<=now || p.exp-p.iat>MAX_ACCESS_LIFETIME_SECONDS) return 401;
    return {owner:env.OWNER,issuedAtUnix:p.iat,expiresAtUnix:p.exp};
  } catch { return 401; }
}

/**
 * Step-up check for sensitive actions. No route uses it yet: the dashboard is
 * read-only. A future write route (M3 dispatch, deploy) must call it after
 * `authorize` succeeds and before any side effect:
 *
 *   const stale=requireFreshAuth(auth); if (stale) return stale;
 *
 * It accepts only a grant whose verified Access `iat` is at most
 * FRESH_AUTH_MAX_AGE_SECONDS old (a future `iat` is already rejected by
 * `authorize`). Otherwise it returns 401 with `error: "reauth_required"`; the UI
 * must turn that into a full-page navigation through Access login, not a retry.
 */
export function requireFreshAuth(grant:Grant,nowMs=Date.now()):Response|null {
  const now=Math.floor(nowMs/1000);
  if (Number.isSafeInteger(grant.issuedAtUnix) && grant.issuedAtUnix<=now &&
      now-grant.issuedAtUnix<=FRESH_AUTH_MAX_AGE_SECONDS) return null;
  return new Response(JSON.stringify({
    error:'reauth_required',reason:'access_login_older_than_max_age',max_age_seconds:FRESH_AUTH_MAX_AGE_SECONDS
  }),{status:401,headers:{...common,'content-type':'application/json'}});
}

// Workers ExecutionContext subset: background refresh of the live provider cache.
export type ExecutionCtx={waitUntil(promise:Promise<unknown>):void};
type SyntheticBillingBinding = Readonly<{
  owner:string; expectedAccount:string; expectedPeriod:string; projection:unknown;
}>;
type WorkerInputs<E extends AccessEnv> = {
  assets:AssetMap;
  readApi(path:string,env:E,accept:string|null,ctx?:ExecutionCtx):Promise<Response>;
  supplemental(path:string,env:E,ctx?:ExecutionCtx):Promise<Response>;
  readMonthly?:(env:E)=>Promise<SyntheticBillingBinding|{reason:BillingReason}>;
  // This dependency is not an Env binding, request field, persisted fixture,
  // network read or feature flag. Only the offline test harness provides it.
  readSyntheticBilling?:()=>SyntheticBillingBinding|null;
};

function allowlistedSummary(s:MonthlySummary):MonthlySummary {
  return {
    schema_version:s.schema_version,source:s.source,scope:s.scope,
    account:s.account,period:s.period,collected_at:s.collected_at,currency:null,
    amounts_reconcile:s.amounts_reconcile,
    gross_amount:s.gross_amount,discount_amount:s.discount_amount,net_amount:s.net_amount,
    groups:s.groups.map(g=>({
      product:g.product,sku:g.sku,unit_type:g.unit_type,quantity:g.quantity,
      gross_amount:g.gross_amount,discount_amount:g.discount_amount,net_amount:g.net_amount
    }))
  };
}

// readApi's JavaScript wrapper caps the Wasm output at the same 32 KiB. Keep the
// bridge bounded independently. Non-v6, invalid or oversized inventory throws,
// which the handler turns into 503; only a missing binding or a not-ready
// billing view preserves the original response (see withBilling).
async function readInventoryV6(response:Response):Promise<Compared> {
  if (response.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='application/json' ||
      Number(response.headers.get('content-length'))>maxInventoryBytes || !response.body) throw Error();
  const clone=response.clone();
  if (!clone.body) throw Error();
  const reader=clone.body.getReader();
  const buffer=new Uint8Array(maxInventoryBytes);
  let size=0;
  try {
    for (;;) {
      const {done,value}=await reader.read();
      if (done) break;
      if (size+value.byteLength>buffer.byteLength) throw Error();
      buffer.set(value,size);
      size+=value.byteLength;
    }
    const inventory=decode(JSON.parse(decoder.decode(buffer.subarray(0,size))));
    if (inventory.schema_version!==6) throw Error();
    return inventory;
  } catch (error) {
    // A rejected candidate will not use either branch. Do not await a tee
    // branch cancellation while its peer is still open.
    void reader.cancel().catch(()=>{});
    void response.body.cancel().catch(()=>{});
    throw error;
  } finally {reader.releaseLock();}
}

async function withBilling(response:Response,grant:Grant,read:()=>SyntheticBillingBinding|null|Promise<SyntheticBillingBinding|{reason:BillingReason}>,live=false) {
  const expiryMs=grant.expiresAtUnix*1000;
  if (expiryMs<=Date.now()) return deny(401);
  // Preserve the existing response unless both trust boundaries pass.
  const inventory=await readInventoryV6(response);
  if(expiryMs<=Date.now())return deny(401);
  const binding=await read();
  if(!binding)return response;
  const wrapper=(github_billing_view:unknown)=>Response.json({inventory,github_billing_view},
    {headers:{...common,vary:'Accept, X-Infra-View'}});
  if('reason' in binding)return wrapper({reason:isBillingReason(binding.reason)?binding.reason:'invalid_summary'});
  if(binding.owner!==grant.owner)return response;
  const now=Date.now();
  if (expiryMs<=now) return deny(401);
  // A long Access session must not extend the billing lease past 15 minutes.
  const date=new Date(now);
  if(live && binding.expectedPeriod!==date.toISOString().slice(0,7))return wrapper({reason:'month_changed'});
  const lease=Math.min(grant.expiresAtUnix,Math.floor(now/1000)+maxBillingLeaseSeconds,
    live?Date.UTC(date.getUTCFullYear(),date.getUTCMonth()+1,1)/1000:Infinity);
  const input={
    expected_account:binding.expectedAccount,
    expected_period:binding.expectedPeriod,
    expires_at_unix:lease,
    verified_monthly_summary:binding.projection
  };
  const checked=billingView(input,now);
  if (checked.state!=='ready') return live?wrapper({reason:'invalid_summary'}):response;
  const github_billing_view={
    expected_account:input.expected_account,expected_period:input.expected_period,
    expires_at_unix:lease,
    verified_monthly_summary:allowlistedSummary(checked.summary)
  };
  if (expiryMs<=Date.now()) return deny(401);
  return wrapper(github_billing_view);
}

// Exact page paths only; never reflect a request-controlled redirect location.
const legacyPages = new Set(['/machines', '/machines/', '/finops', '/finops/', '/activity', '/activity/',
  '/resources', '/resources/', '/compute', '/compute/', '/projects', '/projects/', '/network',
  '/network/', '/policies', '/policies/']);
const canonicalMachinePages = new Map([
  ['/machines/mac', '/machines/mac/'],
  ['/machines/thinkpad-e480', '/machines/thinkpad-e480/'],
  ['/machines/vps', '/machines/vps/']
]);
function pageRedirect(path:string):string|undefined {
  return legacyPages.has(path) ? '/' : canonicalMachinePages.get(path);
}

export function createDashboardWorker<E extends AccessEnv>({assets,readApi,supplemental,readSyntheticBilling,readMonthly}:WorkerInputs<E>) {
  return {
    async fetch(request:Request,env:E,ctx?:ExecutionCtx):Promise<Response> {
      try {
        const url=new URL(request.url);
        if (url.origin!==origin || request.headers.get('host')!==url.host ||
            (request.headers.has('origin') && request.headers.get('origin')!==origin)) return deny(403);
        const auth=await authorize(request,env);
        if (typeof auth==='number') return deny(auth);
        if (request.method!=='GET') return deny(405);
        if (url.search || request.body || request.headers.has('transfer-encoding') ||
            (request.headers.get('content-length')??'0')!=='0') return deny(400);
        const accept=request.headers.get('accept');
        if (url.pathname==='/api/v1/session') return withinGrant(await readApi(url.pathname,env,accept,ctx),auth);
        if (url.pathname==='/api/v1/dashboard') {
          const response=withinGrant(await readApi(url.pathname,env,accept,ctx),auth);
          if(response.status===200 && accept===v6 && request.headers.get('x-infra-view')==='finops-v1'){
            if(readMonthly)return withinGrant(await withBilling(response,auth,()=>readMonthly(env),true),auth);
            if(readSyntheticBilling)return withinGrant(await withBilling(response,auth,readSyntheticBilling),auth);
          }
          return response;
        }
        if (url.pathname==='/api/v1/services') return withinGrant(await supplemental(url.pathname,env,ctx),auth);
        if (['/api/v1/audit','/api/v1/machines','/api/v1/machine-history','/api/v1/activity','/api/v1/storage'].includes(url.pathname))
          return withinGrant(await supplemental(url.pathname,env,ctx),auth);
        const location=pageRedirect(url.pathname);
        if (location!==undefined) return withinGrant(new Response(null,{status:308,headers:{...common,location}}),auth);
        if (!Object.hasOwn(assets,url.pathname)) return deny(404);
        return withinGrant(assetResponse(url.pathname,assets[url.pathname]),auth);
      } catch { return deny(503); }
    }
  };
}
