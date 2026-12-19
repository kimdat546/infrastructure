// Standalone intake. No write route on the owner dashboard.
import {audit} from '../dashboard/src/lib/audit';
const base='https://telemetry.hypercoding.dev/v1/';
import {parseSample} from '../dashboard/src/lib/machine';
import {prune} from './retention';
type Result={meta:{changes:number}};
type Bound={first():Promise<unknown>;run():Promise<Result>};
type Env={
  THINKPAD_RELEASE?:string; VPS_KEY?:string;THINKPAD_KEY?:string;MAC_KEY?:string;
  MACHINES:{prepare(sql:string):{bind(...args:unknown[]):Bound};batch(statements:Bound[]):Promise<Result[]>}
};
type Ctx={waitUntil(promise:Promise<unknown>):void};
const deny=(status:number)=>new Response(null,{status,headers:{'cache-control':'no-store'}});
function bytes(hex:string,size:number){
  if(typeof hex!=='string'||hex.length!==2*size||!/^[0-9a-f]+$/.test(hex))throw Error();
  return Uint8Array.from(hex.match(/../g)!,x=>parseInt(x,16));
}
export default {
  async fetch(req:Request,env:Env,ctx:Ctx){
    if(req.url===base+'stable/thinkpad-e480' && req.method==='GET'&&!req.headers.has('origin')){
      const m=env.THINKPAD_RELEASE;
      if(!m)return deny(204);
      if(!/^infra-v1 thinkpad-e480 [1-9][0-9]{0,9} [0-9]{10} [a-f0-9]{64} [a-f0-9]{128}$/.test(m))return deny(503);
      return new Response(m,{headers:{'cache-control':'no-store','content-type':'text/plain'}});
    }
    const event=req.url===base+'audit';
    if((!event&&req.url!==base+'samples')||req.method!=='POST'||req.headers.has('origin'))return deny(403);
    const length=Number(req.headers.get('content-length'));
    if(!req.body||(req.headers.has('content-length')&&(!Number.isInteger(length)||length<1||length>1536))||req.headers.has('content-encoding')||
       req.headers.get('content-type')!=='application/json')return deny(400);
    try{
      const reader=req.body.getReader(),raw=new Uint8Array(1536);
      let used=0;
      while(true){
        const {done,value}=await reader.read();
        if(done)break;
        if(used+value.length>raw.length){await reader.cancel();return deny(400);}
        raw.set(value,used);
        used+=value.length;
      }
      if(length&&used!==length)return deny(400);
      const envelope=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(raw.subarray(0,used)));
      if(Object.keys(envelope).sort().join(',')!=='body,signature')return deny(400);
      const now=Math.floor(Date.now()/1000);
      if(typeof envelope.body!=='string')return deny(400);
      const v=event?audit(JSON.parse(envelope.body),now):parseSample(envelope.body,now);
      if(now-('sent' in v?v.sent:v.observed)>300)return deny(400);
      const keys={vps:env.VPS_KEY,'thinkpad-e480':env.THINKPAD_KEY,mac:env.MAC_KEY,lab:undefined};
      const key=keys[v.node];
      if(!key||Object.values(keys).filter(x=>x===key).length!==1)return deny(403);
      const pub=await crypto.subtle.importKey('raw',bytes(key,32),'Ed25519',false,['verify']);
      const message=new TextEncoder().encode((event?'infra-audit-v1\n':'infra-agent-v1\n')+envelope.body);
      if(!await crypto.subtle.verify('Ed25519',pub,bytes(envelope.signature,64),message))return deny(403);
      // Only signed device traffic can claim the hourly prune; it never delays the response.
      ctx.waitUntil(prune(env.MACHINES,now).catch(()=>undefined));
      try{
        if('sent' in v){
          // Idempotent retries, one event per device per second, no raw input in D1.
          const r=await env.MACHINES.prepare(
            'INSERT INTO agent_audit(node,trace,received,payload) SELECT ?,?,?,? WHERE NOT EXISTS(SELECT 1 FROM agent_audit WHERE node=? AND received>=? ORDER BY id DESC LIMIT 1) ON CONFLICT(node,trace) DO NOTHING'
          ).bind(v.node,v.trace,now,JSON.stringify(v),v.node,now).run();
          if(r.meta.changes===1)return deny(204);
          const prior=await env.MACHINES.prepare('SELECT id FROM agent_audit WHERE node=? AND trace=?').bind(v.node,v.trace).first();
          return deny(prior?204:429);
        }
        // One transaction: history is appended exactly when the unchanged latest-row rule accepts.
        const [m,r,n]=[v.memory_bytes,v.root_bytes,v.network_bps];
        const [,saved]=await env.MACHINES.batch([env.MACHINES.prepare(
          'INSERT INTO sample_history(node,observed,cpu_bp,memory_total,memory_available,root_total,root_available,rx_bps,tx_bps,uptime_s) SELECT ?,?,?,?,?,?,?,?,?,? WHERE NOT EXISTS(SELECT 1 FROM latest_samples WHERE node=? AND observed>?-60) ON CONFLICT(observed,node) DO NOTHING'
        ).bind(v.node,v.observed,v.cpu_bp,m?.[0]??null,m?.[1]??null,r?.[0]??null,r?.[1]??null,n?.[0]??null,n?.[1]??null,v.uptime_s,v.node,v.observed),
        env.MACHINES.prepare(
          'INSERT INTO latest_samples(node,observed,payload) VALUES (?,?,?) ON CONFLICT(node) DO UPDATE SET observed=excluded.observed,payload=excluded.payload WHERE excluded.observed>=latest_samples.observed+60'
        ).bind(v.node,v.observed,JSON.stringify(v))]);
        return deny(saved.meta.changes===1?204:409);
      }catch{return deny(503);}
    }catch{return deny(400);}
  }
};
