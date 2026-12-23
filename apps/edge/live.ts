// Live provider collection for the dashboard Worker (owner decision 2026-12-19, "option A").
// The Worker reads Cloudflare and GitHub itself with read-only tokens from Worker secrets
// (CF_READ_TOKEN, GH_READ_TOKEN) instead of an operator writing snapshots to D1.
//
// Safety rules:
// - Tokens are read only from env, sent only in the Authorization header to the fixed
//   provider origins, and never logged, cached, echoed or included in an error.
// - Only aggregate counts leave this module: no repository, Worker, zone or account names.
// - Every provider response is checked for scope and completeness; any gap fails the whole
//   refresh (the last cached record keeps being served). Unknown is never turned into zero.
// - Bounded: at most MAX_PROVIDER_CALLS provider subrequests per refresh (Workers Free allows
//   50 per invocation, including Access certs and Cache API calls), per-call and total timeouts,
//   and bounded response bodies.

export interface LiveEnv { CF_READ_TOKEN?:string; GH_READ_TOKEN?:string }
// inventory: the 25-value layout validated by the Rust/Wasm API (see worker-data.ts).
// days: 30 x [utc_midnight, requests, errors, subrequests]; [date,-1,-1,-1] = outside retention.
export type LiveRecord={inventory:number[];days:number[][]};
export type WaitUntil={waitUntil(promise:Promise<unknown>):void};
export type CacheLike={
  match(key:string):Promise<Response|undefined>;
  put(key:string,response:Response):Promise<void>;
};
type Fetcher=(input:string,init:RequestInit)=>Promise<Response>;
type Json=Record<string,any>;

export const GITHUB_OWNER='kimdat546';
export const DASHBOARD_SCRIPT='infra-dashboard';
// Bump when the cached record layout changes; old entries are then ignored and expire.
export const DATA_VERSION='live-v1';
export const FRESH_SECONDS=3600;
// Keep the last good record long enough to serve it (marked stale by Rust after 24 h)
// through provider outages. A record older than this is evicted and the API fails closed.
export const KEEP_SECONDS=7*86400;
// Minimum spacing between refresh attempts across isolates in one location.
export const RETRY_SECONDS=300;
export const MAX_PROVIDER_CALLS=30;
export const CALL_TIMEOUT_MS=8000;
export const REFRESH_BUDGET_MS=25000;
const MAX_BODY_BYTES=4*1024*1024;
const GITHUB_MAX_PAGES=10;
const DAY=86400;
const CF='https://api.cloudflare.com/client/v4';
const GH='https://api.github.com';
export const cacheKeys={
  data:'https://infra.hypercoding.dev/__infra-cache/'+DATA_VERSION+'/record',
  lock:'https://infra.hypercoding.dev/__infra-cache/'+DATA_VERSION+'/refresh-lock'
};

// Error codes are fixed strings (provider, step, HTTP status). Never include a response body,
// header, URL query, token or name in them.
export class LiveError extends Error {
  code:string;
  constructor(code:string){super(code);this.code=code;this.name='LiveError';}
}

async function readBounded(response:Response,code:string):Promise<string> {
  const declared=Number(response.headers.get('content-length'));
  if (declared>MAX_BODY_BYTES || !response.body) { void response.body?.cancel().catch(()=>{}); throw new LiveError(code+':body'); }
  const reader=response.body.getReader();
  const parts:Uint8Array[]=[];
  let size=0;
  for (;;) {
    const {done,value}=await reader.read();
    if (done) break;
    size+=value.byteLength;
    if (size>MAX_BODY_BYTES) { void reader.cancel().catch(()=>{}); throw new LiveError(code+':body'); }
    parts.push(value);
  }
  const all=new Uint8Array(size);
  let offset=0;
  for (const p of parts) { all.set(p,offset); offset+=p.byteLength; }
  return new TextDecoder('utf-8',{fatal:true}).decode(all);
}

// One bounded client per refresh: counts subrequests and enforces both deadlines.
export function boundedClient(fetcher:Fetcher,deadline:number,timeoutMs=CALL_TIMEOUT_MS) {
  let used=0;
  const client=async(url:string,init:RequestInit,code:string):Promise<{status:number;body:any}>=>{
    if (++used>MAX_PROVIDER_CALLS) throw new LiveError('budget:subrequests');
    const remaining=deadline-Date.now();
    if (remaining<=0) throw new LiveError('budget:time');
    const controller=new AbortController();
    const timer=setTimeout(()=>controller.abort(),Math.min(timeoutMs,remaining));
    try {
      const response=await fetcher(url,{...init,redirect:'manual',signal:controller.signal});
      if (response.status>=300 && response.status<400) { void response.body?.cancel().catch(()=>{}); throw new LiveError(code+':redirect'); }
      if(response.status===401||response.status===403){
        void response.body?.cancel().catch(()=>{});
        return {status:response.status,body:null};
      }
      const text=await readBounded(response,code);
      let body:any=null;
      try { body=text?JSON.parse(text):null; } catch { if (response.ok) throw new LiveError(code+':json'); }
      return {status:response.status,body};
    } catch (error) {
      if (error instanceof LiveError) throw error;
      throw new LiveError(code+(controller.signal.aborted?':timeout':':network'));
    } finally { clearTimeout(timer); }
  };
  return Object.assign(client,{used:()=>used});
}
type Client=ReturnType<typeof boundedClient>;

const utc=(s:number)=>new Date(s*1000).toISOString().slice(0,19)+'Z';
const isoDay=(s:number)=>new Date(s*1000).toISOString().slice(0,10);
const count=(n:unknown):n is number=>Number.isSafeInteger(n) && (n as number)>=0 && (n as number)<=2_147_483_647;

// GraphQL: today's totals (account and dashboard Worker) plus the dataset limits for
// Workers analytics, so the 30-day series is clamped to what the plan actually retains.
export const totalsQuery=`query Totals($accountTag: string, $start: string, $end: string) {
  viewer {
    accounts(filter: {accountTag: $accountTag}) {
      accountTag
      settings { workersInvocationsAdaptive { enabled notOlderThan maxDuration } }
      day: workersInvocationsAdaptive(limit: 1, filter: {datetime_geq: $start, datetime_lt: $end}) {
        sum { requests errors subrequests }
      }
      dashboard: workersInvocationsAdaptive(limit: 1, filter: {datetime_geq: $start, datetime_lt: $end, scriptName: "${DASHBOARD_SCRIPT}"}) {
        sum { requests errors subrequests }
      }
    }
  }
}`;
export const historyQuery=`query History($accountTag: string, $start: string, $end: string) {
  viewer {
    accounts(filter: {accountTag: $accountTag}) {
      accountTag
      days: workersInvocationsAdaptive(limit: 32, filter: {datetime_geq: $start, datetime_lt: $end}, orderBy: [date_ASC]) {
        dimensions { date }
        sum { requests errors subrequests }
      }
    }
  }
}`;

/** Number of complete UTC days before `midnight` that Workers analytics can return. */
export function retainedDays(t:number,notOlderThan:number,maxDuration:number):number {
  if (!count(notOlderThan) || !count(maxDuration)) throw new LiveError('cloudflare:analytics_settings');
  const midnight=t-t%DAY;
  // Day j (1 = yesterday) starts at midnight-j*DAY; it is complete only if it is not older
  // than the retention limit, and the query range j*DAY must fit maxDuration.
  const byAge=Math.floor((notOlderThan-(t-midnight))/DAY);
  const byRange=Math.floor(maxDuration/DAY);
  return Math.max(0,Math.min(30,byAge,byRange));
}

export async function readAccountId(call:Client,token:string):Promise<string>{
  const accounts=await call(CF+'/accounts?per_page=50',{method:'GET',
    headers:{authorization:'Bearer '+token,accept:'application/json'}},'cloudflare:accounts');
  const list=accounts.body?.result,info=accounts.body?.result_info;
  if(accounts.status!==200||accounts.body?.success!==true||!Array.isArray(list)||list.length!==1||
      (info?.total_count??1)!==1||(info?.total_pages??1)!==1||(info?.page??1)!==1||
      info?.cursor||info?.next_page||typeof list[0]?.id!=='string'||!/^[a-f0-9]{32}$/.test(list[0].id))
    throw new LiveError('cloudflare:accounts:'+accounts.status);
  return list[0].id;
}

// The account API documents page/per_page (max 50). Count IDs, not plans or zones.
// Never accept a first page as the total if the provider indicates more pages.
async function subscriptionCount(call:Client,base:string,headers:Record<string,string>):Promise<number>{
  const ids=new Set<string>();
  let total:number|undefined,pages:number|undefined;
  for(let page=1;page<=4;page++){
    const r=await call(CF+base+'/subscriptions?page='+page+'&per_page=50',{method:'GET',headers},'cloudflare:subscriptions');
    const rows=r.body?.result,info=r.body?.result_info;
    if(r.status!==200||r.body?.success!==true||!Array.isArray(rows)||rows.length>50||info?.cursor||info?.next_page||
       (info?.page??page)!==page||(info?.count??rows.length)!==rows.length)break;
    const size=info?.per_page??50;
    if(!Number.isSafeInteger(size)||size<1||size>50||rows.length>size)break;
    if(info?.total_count!==undefined){
      if(!count(info.total_count)||(total!==undefined&&total!==info.total_count))break;
      total=info.total_count;
    }
    if(info?.total_pages!==undefined){
      if(!count(info.total_pages)||(pages!==undefined&&pages!==info.total_pages))break;
      pages=info.total_pages;
    }
    for(const row of rows){
      if(typeof row?.id!=='string'||!row.id||ids.has(row.id))return -1;
      ids.add(row.id);
    }
    if((total!==undefined&&ids.size>total)||(pages!==undefined&&page>Math.max(1,pages)))break;
    const more=total!==undefined?ids.size<total:pages!==undefined?page<pages:rows.length===size;
    if(pages!==undefined&&more!==(page<pages))break;
    if(!more)return ids.size;
    if(!rows.length)break;
  }
  return -1; // Unknown rather than a partial count.
}

export async function collectCloudflare(call:Client,token:string,t:number) {
  const headers={authorization:'Bearer '+token,accept:'application/json'};
  const get=(path:string,code:string)=>call(CF+path,{method:'GET',headers},'cloudflare:'+code);
  const account=await readAccountId(call,token);
  const base='/accounts/'+account;
  const lists:[string,string,string][]=[
    ['workers',base+'/workers/scripts','id'],
    ['pages',base+'/pages/projects','id'],
    ['d1',base+'/d1/database','uuid'],
    ['r2',base+'/r2/buckets','name'],
    ['zones','/zones?account.id='+account,'id'],
    ['access',base+'/access/apps','id'],
    ['tunnels',base+'/cfd_tunnel?is_deleted=false','id'],
  ];
  const [counts,subscriptions]=await Promise.all([Promise.all(lists.map(async([name,path,id])=>{
    const res=await get(path,name);
    const rows=res.body?.result?.buckets??res.body?.result;
    const info=res.body?.result_info;
    // Same completeness rules as the retired operator collector: a single, complete page.
    if (res.status!==200 || res.body?.success!==true || !Array.isArray(rows) || rows.length>=100 || info?.cursor ||
        info?.next_page || (info?.page??1)!==1 || (info?.total_pages??1)>1 ||
        (info?.total_count??rows.length)!==rows.length || (info?.count??rows.length)!==rows.length ||
        (info?.total_count==null && info?.per_page && rows.length>=info.per_page) ||
        rows.some((x:Json)=>!x?.[id]) || new Set(rows.map((x:Json)=>x[id])).size!==rows.length)
      throw new LiveError('cloudflare:'+name+':'+res.status);
    if ((name==='zones' && rows.some((x:Json)=>x.account?.id!==account)) ||
        (name==='workers' && !rows.some((x:Json)=>x.id===DASHBOARD_SCRIPT)))
      throw new LiveError('cloudflare:'+name+':scope');
    return rows.length;
  })),subscriptionCount(call,base,headers).catch(()=>-1)]);
  // Billing probes: 1 readable, 0 denied (403), -1 unknown. Only reachability is reported.
  const probes=await Promise.all(['usage','credits'].map(async name=>{
    try {
      const res=await get(base+'/billing/'+name,'billing_'+name);
      return res.status===200 && res.body?.success===true?1:res.status===403?0:-1;
    } catch (error) {
      if (error instanceof LiveError && error.code.startsWith('budget:')) throw error;
      return -1;
    }
  }));
  const graph=async(query:string,from:number,to:number,code:string)=>{
    const res=await call(CF+'/graphql',{method:'POST',headers:{...headers,'content-type':'application/json'},
      body:JSON.stringify({query,variables:{accountTag:account,start:utc(from),end:utc(to)}})},'cloudflare:'+code);
    const a=res.body?.data?.viewer?.accounts;
    if (res.status!==200 || res.body?.errors?.length || !Array.isArray(a) || a.length!==1 || a[0].accountTag!==account)
      throw new LiveError('cloudflare:'+code+':'+res.status);
    return a[0];
  };
  const midnight=t-t%DAY;
  const today=await graph(totalsQuery,midnight,t-t%60,'graphql_totals');
  const settings=today.settings?.workersInvocationsAdaptive;
  if (!settings || settings.enabled!==true) throw new LiveError('cloudflare:analytics_settings');
  const retained=retainedDays(t,settings.notOlderThan,settings.maxDuration);
  const traffic:number[]=[];
  for (const group of [today.day,today.dashboard]) {
    // No group in an analytics window that the plan retains means no invocations.
    if (!Array.isArray(group) || group.length>1) throw new LiveError('cloudflare:graphql_totals:shape');
    const s=group[0]?.sum??{requests:0,errors:0,subrequests:0};
    if (![s.requests,s.errors,s.subrequests].every(count)) throw new LiveError('cloudflare:graphql_totals:values');
    traffic.push(s.requests,s.errors,s.subrequests);
  }
  const byDate=new Map<string,number[]>();
  if (retained>0) {
    const history=await graph(historyQuery,midnight-retained*DAY,midnight,'graphql_history');
    if (!Array.isArray(history.days) || history.days.length>retained) throw new LiveError('cloudflare:graphql_history:shape');
    for (const r of history.days) {
      const date=r?.dimensions?.date,s=r?.sum;
      if (typeof date!=='string' || byDate.has(date) || !s || ![s.requests,s.errors,s.subrequests].every(count) ||
          s.errors>s.requests) throw new LiveError('cloudflare:graphql_history:values');
      byDate.set(date,[s.requests,s.errors,s.subrequests]);
    }
  }
  const days:number[][]=[];
  for (let i=0;i<30;i++) {
    const start=midnight-(30-i)*DAY;
    const available=30-i<=retained;
    const row=byDate.get(isoDay(start));
    if (row && !available) throw new LiveError('cloudflare:graphql_history:range');
    byDate.delete(isoDay(start));
    // A retained day without a group had no invocations; an older day is unknown (-1), never 0.
    days.push(available?[start,...(row??[0,0,0])]:[start,-1,-1,-1]);
  }
  if (byDate.size) throw new LiveError('cloudflare:graphql_history:range');
  return {counts,subscriptions,usage:probes[0],credits:probes[1],traffic,days,retained};
}

export async function collectGithub(call:Client,token:string) {
  const headers={authorization:'Bearer '+token,accept:'application/vnd.github+json',
    'x-github-api-version':'2022-11-28','user-agent':'infra-dashboard-worker'};
  const user=await call(GH+'/user',{method:'GET',headers},'github:user');
  if (user.status!==200 || user.body?.login!==GITHUB_OWNER) throw new LiveError('github:user:'+user.status);
  const seen=new Set<number>();
  let publicCount=0,privateCount=0,archived=0,project=false;
  for (let page=1;page<=GITHUB_MAX_PAGES;page++) {
    const res=await call(GH+'/user/repos?affiliation=owner&per_page=100&sort=full_name&page='+page,
      {method:'GET',headers},'github:repos');
    const items=res.body;
    if (res.status!==200 || !Array.isArray(items) || items.length>100) throw new LiveError('github:repos:'+res.status);
    for (const r of items) {
      if (!Number.isSafeInteger(r?.id) || seen.has(r.id)) throw new LiveError('github:repos:shape');
      seen.add(r.id);
      // Count only repositories owned by the account, never collaborator or organization ones.
      if (r.owner?.login!==GITHUB_OWNER) continue;
      if (typeof r.archived!=='boolean' || !['public','private'].includes(r.visibility))
        throw new LiveError('github:repos:shape');
      project ||= r.name==='infrastructure';
      if (r.visibility==='public') publicCount++; else privateCount++;
      if (r.archived) archived++;
    }
    if (items.length<100) {
      if (!project) throw new LiveError('github:repos:scope');
      return [publicCount,privateCount,archived];
    }
  }
  throw new LiveError('github:repos:incomplete');
}

export async function collect(env:LiveEnv,fetcher:Fetcher,nowMs=Date.now(),timeoutMs=CALL_TIMEOUT_MS):Promise<LiveRecord> {
  const cf=env.CF_READ_TOKEN,gh=env.GH_READ_TOKEN;
  if (typeof cf!=='string' || !cf || typeof gh!=='string' || !gh) throw new LiveError('config:tokens');
  const t=Math.floor(nowMs/1000);
  // Rust needs at least one complete UTC minute today.
  if (t%DAY<60) throw new LiveError('clock:first_minute');
  const call=boundedClient(fetcher,Date.now()+REFRESH_BUDGET_MS,timeoutMs);
  const [cloud,github]=await Promise.all([collectCloudflare(call,cf,t),collectGithub(call,gh)]);
  // Deployment projects/ready/failed/missing and provider costs have no source in this Worker:
  // -1 = unknown (rendered as null / "unknown" by Rust).
  const inventory=[t,...cloud.counts,...github,-1,-1,-1,-1,cloud.subscriptions,cloud.usage,cloud.credits,-1,...cloud.traffic];
  if (inventory.length!==25 || !inventory.every(Number.isSafeInteger)) throw new LiveError('record:shape');
  return {inventory,days:cloud.days};
}

/** Structural check for a cached record; full validation is the Rust/Wasm render. */
export function wellFormed(value:unknown):value is LiveRecord {
  const v=value as LiveRecord;
  return !!v && typeof v==='object' && Array.isArray(v.inventory) && v.inventory.length===25 &&
    v.inventory.every(Number.isSafeInteger) && Array.isArray(v.days) && v.days.length===30 &&
    v.days.every(d=>Array.isArray(d) && d.length===4 && d.every(Number.isSafeInteger)) &&
    Object.keys(v).length===2;
}

export async function readCached(cache:CacheLike):Promise<LiveRecord|null> {
  try {
    const hit=await cache.match(cacheKeys.data);
    if (!hit || hit.status!==200) return null;
    const text=await hit.text();
    if (text.length>16384) return null;
    const value=JSON.parse(text);
    return wellFormed(value)?value:null;
  } catch { return null; }
}

type Deps={
  env:LiveEnv; cache:CacheLike; fetcher:Fetcher; ctx?:WaitUntil|undefined;
  // Rust/Wasm acceptance of a candidate record (same checks as serving it).
  accept(record:LiveRecord):boolean;
  log?:(message:string)=>void;
  nowMs?:()=>number;
  timeoutMs?:number;
};

// One refresh per isolate at a time; the cache lock spaces attempts across isolates.
let inflight:Promise<LiveRecord|null>|null=null;
export function refresh(deps:Deps):Promise<LiveRecord|null> {
  if (inflight) return inflight;
  const log=deps.log??((m:string)=>console.warn(m));
  const now=deps.nowMs??Date.now;
  inflight=(async()=>{
    try {
      if (await deps.cache.match(cacheKeys.lock)) return null;
      await deps.cache.put(cacheKeys.lock,new Response('1',{headers:{'cache-control':'max-age='+RETRY_SECONDS}}));
      const record=await collect(deps.env,deps.fetcher,now(),deps.timeoutMs);
      if (!deps.accept(record)) throw new LiveError('record:rejected');
      await deps.cache.put(cacheKeys.data,new Response(JSON.stringify(record),{headers:{
        'content-type':'application/json','cache-control':'max-age='+KEEP_SECONDS}}));
      return record;
    } catch (error) {
      // Fixed code only: no message text from providers, no token, no names.
      log('live_data_refresh_failed '+(error instanceof LiveError?error.code:'internal'));
      return null;
    }
  })().finally(()=>{inflight=null;});
  return inflight;
}

/**
 * Serve the cached record; refresh in the background when it is older than one hour
 * (stale-while-revalidate). With nothing cached, refresh inline; null means fail closed.
 */
export async function liveRecord(deps:Deps):Promise<LiveRecord|null> {
  const now=Math.floor((deps.nowMs??Date.now)()/1000);
  const cached=await readCached(deps.cache);
  if (cached && cached.inventory[0]<=now && now-cached.inventory[0]<FRESH_SECONDS) return cached;
  if (cached) {
    const pending=refresh(deps);
    if (deps.ctx) deps.ctx.waitUntil(pending); else void pending;
    return cached;
  }
  return refresh(deps);
}

export function resetForTests() { inflight=null; }
