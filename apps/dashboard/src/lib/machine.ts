export const hosts=['vps','thinkpad-e480','mac'] as const;
export type Host=typeof hosts[number];
type Pair=[number,number]|null;
export const memoryPressures=['normal','warn','critical'] as const;
export const thermalStates=['nominal','fair','serious','critical'] as const;
/** Linux pressure stall information in basis points: cpu `some` avg10/60/300; memory and io `some` then `full`. */
export type Psi={cpu:number[]|null;memory:number[]|null;io:number[]|null};
type Base={node:Host|'lab';observed:number;cpu_bp:number|null;
  memory_bytes:Pair;root_bytes:Pair;network_bps:Pair;uptime_s:number|null};
/** Overload signals added in schema 2. Every field is null when the platform does not report it. */
export type Overload={
  load_x100:[number,number,number]|null; // 1/5/15-minute load average ×100
  swap_bytes:Pair;                        // [used,total]
  psi_bp:Psi|null;                        // Linux only
  temp_dc:number|null;                    // Linux max CPU/package temperature, tenths of °C
  mem_pressure:typeof memoryPressures[number]|null; // macOS kernel level
  thermal:typeof thermalStates[number]|null;        // macOS NSProcessInfo.thermalState
  cpu_limit_pct:number|null;              // macOS pmset CPU_Speed_Limit, when recorded
};
export type SampleV1=Base&{schema:1};
export type SampleV2=Base&Overload&{schema:2};
export type Sample=SampleV1|SampleV2;
/** A sample of either schema with every schema 2 field present (null for schema 1). */
export type Reading=Base&Overload&{schema:1|2};
const v1keys=['cpu_bp','memory_bytes','network_bps','node','observed','root_bytes','schema','uptime_s'];
const overloadKeys=['cpu_limit_pct','load_x100','mem_pressure','psi_bp','swap_bytes','temp_dc','thermal'] as const;
const v2keys=[...v1keys,...overloadKeys].sort();
/** Body cap shared with the agent and the machine_status CHECK; the largest schema 2 body is well below it. */
export const SAMPLE_MAX=1024;
const bounded=(n:unknown,limit:number)=>typeof n==='number'&&Number.isSafeInteger(n)&&n>=0&&n<=limit;
function pair(p:unknown,storage:boolean){
  return p===null || (Array.isArray(p) && p.length===2 && p.every(n=>bounded(n,Number.MAX_SAFE_INTEGER)) &&
    (!storage || p[0]>0 && p[1]<=p[0]));
}
const list=(p:unknown,n:number,limit:number)=>Array.isArray(p)&&p.length===n&&p.every(x=>bounded(x,limit));
const nullable=(x:unknown,ok:(x:unknown)=>boolean)=>x===null||ok(x);
function psi(p:unknown){
  if(!p||typeof p!=='object'||Array.isArray(p)||Object.keys(p).sort().join('|')!=='cpu|io|memory')return false;
  const o=p as Record<string,unknown>;
  return nullable(o.cpu,x=>list(x,3,10000))&&nullable(o.memory,x=>list(x,6,10000))&&nullable(o.io,x=>list(x,6,10000));
}
function overload(v:Record<string,unknown>){
  return nullable(v.load_x100,x=>list(x,3,100_000_000))&&
    nullable(v.swap_bytes,x=>pair(x,false)&&(x as number[])[0]<=(x as number[])[1])&&
    nullable(v.psi_bp,psi)&&
    nullable(v.temp_dc,x=>typeof x==='number'&&Number.isSafeInteger(x)&&x>=-400&&x<=1500)&&
    nullable(v.mem_pressure,x=>memoryPressures.includes(x as never))&&
    nullable(v.thermal,x=>thermalStates.includes(x as never))&&
    nullable(v.cpu_limit_pct,x=>bounded(x,100));
}
export function parseSample(raw:unknown,now:number,local=false):Sample{
  if(typeof raw!=='string'||raw.length>SAMPLE_MAX)throw Error('Bad sample');
  const v=JSON.parse(raw);
  if(!v||typeof v!=='object'||Array.isArray(v)||![1,2].includes(v.schema)||
    Object.keys(v).sort().join('|')!==(v.schema===1?v1keys:v2keys).join('|')||
    !(hosts.includes(v.node)||(local&&v.node==='lab'))||
    !bounded(v.observed,now+60)||v.observed<1700000000||
    !(v.cpu_bp===null||bounded(v.cpu_bp,10000))||!(v.uptime_s===null||bounded(v.uptime_s,v.observed))||
    !pair(v.memory_bytes,true)||!pair(v.root_bytes,true)||!pair(v.network_bps,false)||
    (v.schema===2&&!overload(v))||
    (v.cpu_bp===null&&v.memory_bytes===null&&v.uptime_s===null))throw Error('Invalid machine sample');
  return v;
}
/** Null-safe view for API consumers: schema 1 rows gain the schema 2 fields as null. */
export function reading(s:Sample):Reading{
  if(s.schema===2)return s;
  return {...s,...Object.fromEntries(overloadKeys.map(k=>[k,null])) as Overload};
}

/** Shared strict list decoder for the Worker and native browser-controller tests. */
export function devices(input:unknown,now:number):Sample[]|null{
  if(input===null)return null;
  if(!Array.isArray(input)||input.length>3)throw Error('Invalid devices');
  const samples=input.map(x=>parseSample(JSON.stringify(x),now));
  if(new Set(samples.map(x=>x.node)).size!==samples.length)throw Error('Duplicate device');
  return samples;
}
