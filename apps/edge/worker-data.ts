import {audit} from '../dashboard/src/lib/audit';
// Cloudflare HTTP, Access and Web Crypto adapter. Rust/Wasm owns the API payload.
import {observations,devices} from '../dashboard/src/lib/operations';
import {hosts} from '../dashboard/src/lib/machine';
import api from './api.wasm';
import storageQuery from './storage.graphql';
import {storageEvidence} from './storage';
import {servicesRead} from './services';
import {common,deny,type AccessEnv} from './worker-http';

import {monthlyRead,wasmProject} from './github-monthly';
import {GITHUB_OWNER,liveRecord,type LiveEnv,type LiveRecord,type WaitUntil} from './live';

type Rows={all():Promise<{results:Record<string,unknown>[]}>};
type QueryDB={prepare(sql:string):Rows&{bind(...args:unknown[]):Rows}};
// No HISTORY binding: the dashboard reads live provider data (live.ts), not D1 observations.
interface Env extends AccessEnv, LiveEnv { MACHINES?:QueryDB }
interface Rust {
  memory: WebAssembly.Memory;
  session(): bigint;
  dashboard(...numbers:number[]): bigint;
  push_day(...numbers:number[]):number;
  inventory(...numbers:number[]): bigint;
}
const v6='application/vnd.infra.inventory.v6+json';
function output(wasm:Rust,result:bigint):Response|null {
  const start=Number(result>>32n), size=Number(result&0xffffffffn);
  if (!size || size>32768) return null;
  return new Response(wasm.memory.buffer.slice(start,start+size),{headers:{...common,'content-type':'application/json'}});
}
// Validate a record and render it through a fresh Rust/Wasm instance for the negotiated
// schema version. The same checks gate both serving and caching a refreshed record.
export function render(record:LiveRecord,accept:string|null,now:number):Response|null {
  const values=record.inventory,days=record.days;
  if (!Array.isArray(values) || values.length!==25 || !Number.isInteger(values[0]) ||
      values[0]<1_700_000_000 || values[0]>0xffffffff || values[0]>now ||
      !values.slice(1,19).every(n=>Number.isInteger(n) && n>=-1 && n<=1_000_000) ||
      !values.slice(19).every(n=>Number.isInteger(n) && n>=0 && n<=2_147_483_647)) return null;
  const wasm=new WebAssembly.Instance(api).exports as unknown as Rust;
  const reference=accept===v6;
  const history=reference || accept==='application/vnd.infra.inventory.v5+json';
  const traffic=history || accept==='application/vnd.infra.inventory.v4+json';
  const expanded=traffic || accept==='application/vnd.infra.inventory.v3+json';
  if (history) {
    if (!Array.isArray(days) || days.length!==30) return null;
    for (const day of days) {
      // [date,-1,-1,-1] marks a day outside the analytics retention window (Rust emits null).
      const missing=Array.isArray(day) && day.length===4 && day.slice(1).every(n=>n===-1);
      if (!Array.isArray(day) || day.length!==4 || !Number.isSafeInteger(day[0]) || day[0]<0 || day[0]>0xffffffff ||
          (!missing && !day.slice(1).every(n=>Number.isSafeInteger(n) && n>=0 && n<=0x7fffffff)) ||
          wasm.push_day(values[0],...day)!==1) return null;
    }
  }
  return output(wasm,expanded
    ? wasm.inventory(values[0],now,...values.slice(1,19),reference?3:history?2:Number(traffic),...values.slice(19))
    : wasm.dashboard(values[0],now,...values.slice(1,8)));
}
const defaultCache=()=>(globalThis as unknown as {caches:{default:Cache}}).caches.default as unknown as
  {match(k:string):Promise<Response|undefined>;put(k:string,r:Response):Promise<void>};
export async function readMonthly(env:Env){
  const result=await monthlyRead(env,defaultCache(),wasmProject(api));
  if('reason' in result)return result;
  return {owner:env.OWNER,expectedAccount:GITHUB_OWNER,expectedPeriod:result.summary.period,projection:result.summary};
}
function record(env:Env,ctx?:WaitUntil) {
  return liveRecord({env,ctx,cache:defaultCache(),fetcher:(u,i)=>fetch(u,i),
    accept:r=>render(r,v6,Math.floor(Date.now()/1000))!==null});
}
export async function readApi(path:string,env:Env,accept:string|null,ctx?:WaitUntil) {
  if (path==='/api/v1/session') {
    const wasm=new WebAssembly.Instance(api).exports as unknown as Rust;
    return output(wasm,wasm.session()) ?? deny(503);
  }
  const live=await record(env,ctx);
  if (!live) return deny(503);
  return render(live,accept,Math.floor(Date.now()/1000)) ?? deny(503);
}
function json(value:unknown){
  return Response.json(value,{headers:common});
}
export async function supplemental(path:string,env:Env,ctx?:WaitUntil){
  const now=Math.floor(Date.now()/1000);
  if(path==='/api/v1/services')return json(await servicesRead(env,defaultCache()));
  if(path==='/api/v1/storage'){
    return json(await storageEvidence(defaultCache(),env.CF_READ_TOKEN,storageQuery,fetch,now));
  }
  if(path==='/api/v1/audit'){
    if(!env.MACHINES)return json(null);
    const rows=await env.MACHINES.prepare('SELECT node,trace,payload FROM agent_audit ORDER BY id DESC LIMIT 20').all();
    return json(rows.results.map(r=>{
      if(typeof r.payload!=='string'||r.payload.length>512)throw Error();
      const a=audit(JSON.parse(r.payload),now);
      if(a.node!==r.node||a.trace!==r.trace)throw Error();
      return a;
    }));
  }
  if(path==='/api/v1/machines'){
    if(!env.MACHINES)return json(null);
    const rows=await env.MACHINES.prepare('SELECT node, observed, payload FROM machine_status ORDER BY node LIMIT 4').all();
    return json(devices(rows.results.map(r=>{
      if(typeof r.payload!=='string'||r.payload.length>1024)throw Error();
      const x=JSON.parse(r.payload);
      if(x.node!==r.node||x.observed!==r.observed)throw Error();
      return x;
    }),now));
  }
  if(path==='/api/v1/machine-history'){
    if(!env.MACHINES)return json(null);
    return json(await machineHistory(env.MACHINES,now));
  }
  // /api/v1/activity: the latest live reading only (no stored observation history).
  const live=await record(env,ctx);
  if (!live) return deny(503);
  return json(observations([[live.inventory[0],live.inventory[19],live.inventory[20]]],now));
}

// Read-only hourly aggregates for the last seven days, every node, from machine_metrics.
// At most 3 nodes x 169 hours; reads about 288 rows per node per day of window.
// Averages describe sustained load; worst-of-hour values (max temperature, pressure level and
// thermal state, min CPU speed limit) keep short overloads visible. Schema 1 rows give null.
export const historyHours=7*24;
const avg=(expr:string,name:string)=>`CAST(round(avg(${expr})) AS INTEGER) AS ${name},`;
const historySql='SELECT node,observed/3600*3600 AS hour,count(*) AS samples,'+
  avg('cpu_bp','cpu_bp')+avg('memory_total-memory_available','memory_used')+avg('memory_total','memory_total')+
  avg('root_total-root_available','root_used')+avg('root_total','root_total')+avg('rx_bps','rx_bps')+avg('tx_bps','tx_bps')+
  avg('load1_x100','load1_x100')+avg('swap_used','swap_used')+avg('swap_total','swap_total')+
  avg('psi_cpu_bp','psi_cpu_bp')+avg('psi_memory_bp','psi_memory_bp')+avg('psi_memory_full_bp','psi_memory_full_bp')+
  avg('psi_io_bp','psi_io_bp')+
  'max(temp_dc) AS temp_dc_max,max(mem_pressure) AS mem_pressure_max,max(thermal) AS thermal_max,min(cpu_limit_pct) AS cpu_limit_min '+
  'FROM machine_metrics WHERE observed>=? GROUP BY node,hour ORDER BY node,hour LIMIT 600';
const historyFields=['cpu_bp','memory_used','memory_total','root_used','root_total','rx_bps','tx_bps',
  'load1_x100','swap_used','swap_total','psi_cpu_bp','psi_memory_bp','psi_memory_full_bp','psi_io_bp',
  'temp_dc_max','mem_pressure_max','thermal_max','cpu_limit_min'] as const;
const historyLimits:Partial<Record<typeof historyFields[number],[number,number]>>={temp_dc_max:[-400,1500],
  mem_pressure_max:[0,2],thermal_max:[0,3],cpu_limit_min:[0,100]};
export async function machineHistory(db:QueryDB,now:number){
  const since=now-now%3600-historyHours*3600;
  const rows=await db.prepare(historySql).bind(since).all();
  return rows.results.map(r=>{
    if(!hosts.includes(r.node as never)||!Number.isSafeInteger(r.hour)||(r.hour as number)<since||(r.hour as number)>now+60||
       !Number.isSafeInteger(r.samples)||(r.samples as number)<1||(r.samples as number)>60)throw Error();
    for(const k of historyFields){
      const [lo,hi]=historyLimits[k]??[0,Number.MAX_SAFE_INTEGER];
      if(r[k]!==null&&!(Number.isSafeInteger(r[k])&&(r[k] as number)>=lo&&(r[k] as number)<=hi))throw Error();
    }
    return Object.fromEntries(['node','hour','samples',...historyFields].map(k=>[k,r[k]]));
  });
}
