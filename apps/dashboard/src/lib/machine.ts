export const hosts=['vps','thinkpad-e480','mac'] as const;
export type Host=typeof hosts[number];
type Pair=[number,number]|null;
export type Sample={schema:1;node:Host|'lab';observed:number;cpu_bp:number|null;
  memory_bytes:Pair;root_bytes:Pair;network_bps:Pair;uptime_s:number|null};
const keys=['cpu_bp','memory_bytes','network_bps','node','observed','root_bytes','schema','uptime_s'];
const bounded=(n:unknown,limit:number)=>typeof n==='number'&&Number.isSafeInteger(n)&&n>=0&&n<=limit;
function pair(p:unknown,storage:boolean){
  return p===null || (Array.isArray(p) && p.length===2 && p.every(n=>bounded(n,Number.MAX_SAFE_INTEGER)) &&
    (!storage || p[0]>0 && p[1]<=p[0]));
}
export function parseSample(raw:unknown,now:number,local=false):Sample{
  if(typeof raw!=='string'||raw.length>1024)throw Error('Bad sample');
  const v=JSON.parse(raw);
  if(!v||typeof v!=='object'||Array.isArray(v)||Object.keys(v).sort().join('|')!==keys.join('|')||
    v.schema!==1||!(hosts.includes(v.node)||(local&&v.node==='lab'))||
    !bounded(v.observed,now+60)||v.observed<1700000000||
    !(v.cpu_bp===null||bounded(v.cpu_bp,10000))||!(v.uptime_s===null||bounded(v.uptime_s,v.observed))||
    !pair(v.memory_bytes,true)||!pair(v.root_bytes,true)||!pair(v.network_bps,false)||
    (v.cpu_bp===null&&v.memory_bytes===null&&v.uptime_s===null))throw Error('Invalid machine sample');
  return v;
}
