import {audit} from '../dashboard/src/lib/audit';
// Cloudflare HTTP, Access and Web Crypto adapter. Rust/Wasm owns the API payload.
import {storageDays,observations,devices} from '../dashboard/src/lib/operations';
import api from './api.wasm';
import assets from './assets.js';

type QueryDB={prepare(sql:string):{first():Promise<{observed:number; inventory:string; days:string}|null>;all():Promise<{results:Record<string,unknown>[]}>}};
interface Env { STORAGE?:string; MACHINES?:QueryDB; ISSUER: string; AUDIENCE: string; OWNER: string; HISTORY: QueryDB }
type KeyMap = Map<string, CryptoKey>;
const origin = 'https://infra.hypercoding.dev';
const decoder = new TextDecoder('utf-8', {fatal:true});
const algorithm = { name:'RSASSA-PKCS1-v1_5', hash:'SHA-256' };
const common = {
  'cache-control':'private, no-store',
  'referrer-policy':'no-referrer',
  'x-frame-options':'DENY',
  'x-content-type-options':'nosniff',
  'content-security-policy':"default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
};
function deny(status: number) {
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

async function authorize(request:Request,env:Env) {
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
        p.iat>now || p.nbf>now || p.exp<=now || p.exp-p.iat>900) return 401;
    return 200;
  } catch { return 401; }
}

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
export default {
  async fetch(request:Request,env:Env):Promise<Response> {
    try {
      const url=new URL(request.url);
      if (url.origin!==origin || request.headers.get('host')!==url.host ||
          (request.headers.has('origin') && request.headers.get('origin')!==origin)) return deny(403);
      const auth=await authorize(request,env);
      if (auth!==200) return deny(auth);
      if (request.method!=='GET') return deny(405);
      if (url.search || request.body || request.headers.has('transfer-encoding') ||
          (request.headers.get('content-length')??'0')!=='0') return deny(400);
      if (['/api/v1/session','/api/v1/dashboard'].includes(url.pathname)) return await readApi(url.pathname,env,request.headers.get('accept'));
      if (['/api/v1/audit','/api/v1/machines','/api/v1/activity','/api/v1/storage'].includes(url.pathname)) return await supplemental(url.pathname,env);
      if (!Object.hasOwn(assets,url.pathname)) return deny(404);
      const [mime,body]=assets[url.pathname];
      return new Response(body,{headers:{...common, 'content-type':mime,
        'content-security-policy':"frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'"}});
    } catch { return deny(503); }
  }
};
