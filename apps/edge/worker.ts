import {audit} from '../dashboard/src/lib/audit';
// Cloudflare HTTP, Access and Web Crypto adapter. Rust/Wasm owns the API payload.
import {storageDays,observations,devices} from '../dashboard/src/lib/operations';
import api from './api.wasm';
import assets from './assets.js';
import {common,createDashboardWorker,deny,type AccessEnv} from './worker-http';

type QueryDB={prepare(sql:string):{first():Promise<{observed:number; inventory:string; days:string}|null>;all():Promise<{results:Record<string,unknown>[]}>}};
interface Env extends AccessEnv { STORAGE?:string; MACHINES?:QueryDB; HISTORY: QueryDB }
interface Rust {
  memory: WebAssembly.Memory;
  session(): bigint;
  dashboard(...numbers:number[]): bigint;
  push_day(...numbers:number[]):number;
  inventory(...numbers:number[]): bigint;
}
async function readApi(path:string,env:Env,accept:string|null) {
  const wasm=new WebAssembly.Instance(api).exports as unknown as Rust;
  let result:bigint;
  if (path==='/api/v1/session') result=wasm.session();
  else {
    const row=await env.HISTORY.prepare(
      'SELECT observed, inventory, days FROM observations ORDER BY observed DESC LIMIT 1'
    ).first();
    if(!row || typeof row.inventory!=='string' || row.inventory.length>1024 ||
       typeof row.days!=='string' || row.days.length>4096) return deny(503);
    const values:unknown=JSON.parse(row.inventory);
    if (!Array.isArray(values) || values.length!==25 || values[0]!==row.observed || !Number.isInteger(values[0]) ||
        values[0]<1_700_000_000 || values[0]>0xffffffff ||
        !values.slice(1,19).every(n=>Number.isInteger(n) && n>=-1 && n<=1_000_000) ||
        !values.slice(19).every(n=>Number.isInteger(n) && n>=0 && n<=2_147_483_647)) return deny(503);
    const now=Math.floor(Date.now()/1000);
    const reference=accept==='application/vnd.infra.inventory.v6+json';
    const history=reference || accept==='application/vnd.infra.inventory.v5+json';
    const traffic=history || accept==='application/vnd.infra.inventory.v4+json';
    const expanded=traffic || accept==='application/vnd.infra.inventory.v3+json';
    if(history) {
      const days:unknown=JSON.parse(row.days);
      if(!Array.isArray(days) || days.length!==30) return deny(503);
      for(const day of days) {
        if(!Array.isArray(day) || day.length!==4 ||
           !day.every((n,i)=>Number.isSafeInteger(n) && n>=0 && n<=(i===0?0xffffffff:0x7fffffff)) ||
           wasm.push_day(row.observed,...day)!==1) return deny(503);
      }
    }
    result=expanded
      ? wasm.inventory(values[0],now,...values.slice(1,19),reference?3:history?2:Number(traffic),...values.slice(19))
      : wasm.dashboard(values[0],now,...values.slice(1,8));
  }
  const start=Number(result>>32n), size=Number(result&0xffffffffn);
  if (!size || size>32768) return deny(503);
  return new Response(wasm.memory.buffer.slice(start,start+size),{headers:{...common,'content-type':'application/json'}});
}
function json(value:unknown){
  return Response.json(value,{headers:common});
}
async function supplemental(path:string,env:Env){
  const now=Math.floor(Date.now()/1000);
  if(path==='/api/v1/storage'){
    if(!env.STORAGE||env.STORAGE.length>2048)return deny(503);
    return json(storageDays(JSON.parse(env.STORAGE),now));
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
    const rows=await env.MACHINES.prepare('SELECT node, observed, payload FROM latest_samples ORDER BY node LIMIT 4').all();
    return json(devices(rows.results.map(r=>{
      if(typeof r.payload!=='string'||r.payload.length>1024)throw Error();
      const x=JSON.parse(r.payload);
      if(x.node!==r.node||x.observed!==r.observed)throw Error();
      return x;
    }),now));
  }
  const rows=await env.HISTORY.prepare(
    "SELECT observed,json_extract(inventory,'$[19]') AS requests,json_extract(inventory,'$[20]') AS errors FROM observations ORDER BY observed DESC LIMIT 8"
  ).all();
  return json(observations(rows.results.map(r=>[r.observed,r.requests,r.errors]),now));
}
// Do not bind synthetic billing or a provider source in the deployable entry.
export default createDashboardWorker({readApi,supplemental,assets});
