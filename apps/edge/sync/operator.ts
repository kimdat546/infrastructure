// Scoped operations for a new connector session. Compile with the reviewed refresh.ts.
// No network operations or account credentials in the local Node subprocess.
type ObjectData=Record<string,any>;
type RequestFn=(x:ObjectData)=>Promise<any>;

export async function releasePart(request:RequestFn,account:string,database:string,index:number){
  const path='/accounts/'+account+'/workers/scripts/infra-dashboard';
  const get=async(p:string)=>(await request({method:'GET',path:path+p})).result;
  const versions=(await get('/deployments')).deployments[0].versions;
  const settings=await get('/settings');
  const binding=settings.bindings.filter((b:ObjectData)=>b.name==='HISTORY');
  if(versions.length!==1 || versions[0].percentage!==100 ||
     binding.length!==1 || binding[0].type!=='d1' || binding[0].id!==database)
    throw Error('Unexpected deployment or history binding');
  if(index===0){
    const base='/accounts/'+account;
    const scoped=async(suffix:string)=>(await request({method:'GET',path:base+suffix})).result;
    const host='infra.hypercoding.dev';
    const applications=(await scoped('/access/apps')).filter((a:ObjectData)=>a.domain===host);
    const app=applications[0],policy=app?.policies?.[0];
    const domains=(await scoped('/workers/domains')).filter((d:ObjectData)=>d.hostname===host);
    // allowed_idps must be a non-empty, duplicate-free list of existing IdPs of an
    // allowlisted type. An empty list means "all IdPs" and fails closed.
    const idpTypes=['onetimepin','github'];
    // 15 minutes until the owner lengthens it; 7 days (owner decision 2026-12-19)
    // once the Worker that accepts 7-day assertions is deployed. Nothing else.
    const sessionDurations=['15m','168h'];
    const idps=await scoped('/access/identity_providers');
    const allowed=app?.allowed_idps;
    const idpsOk=Array.isArray(idps) && Array.isArray(allowed) && allowed.length>0 &&
      new Set(allowed).size===allowed.length && allowed.every((id:unknown)=>{
        const match=idps.filter((i:ObjectData)=>typeof id==='string' && i?.id===id);
        return match.length===1 && idpTypes.includes(match[0].type);
      });
    const sub=await get('/subdomain');
    if(applications.length!==1 || app.type!=='self_hosted' ||
       !idpsOk ||
       app.destinations?.length!==1 || app.destinations[0].uri!==host ||
       !sessionDurations.includes(app.session_duration) || !app.http_only_cookie_attribute ||
       app.options_preflight_bypass || app.allow_authenticate_via_warp ||
       app.policies?.length!==1 || policy?.decision!=='allow' ||
       policy.include?.length!==1 || !policy.include[0]?.email?.email ||
       domains.length!==1 || !domains[0].enabled || domains[0].previews_enabled ||
       domains[0].service!=='infra-dashboard' || sub.enabled || sub.previews_enabled)
      throw Error('Dashboard access configuration changed');
  }
  const data=await request({method:'GET',path});
  if(!(data instanceof Uint8Array)||data.length>600000) throw Error('Worker response');
  const decoder=new TextDecoder();
  const boundary=decoder.decode(data.slice(0,160)).split('\r\n')[0];
  if(!boundary.startsWith('--') || boundary.length>100) throw Error('Multipart boundary');
  const pat=new TextEncoder().encode(boundary);
  const starts:number[]=[];
  for(let i=0;i<data.length;i++)
    if(data[i]===pat[0] && pat.every((b,j)=>data[i+j]===b)) starts.push(i);
  if(starts.length!==4) throw Error('Unexpected module count');
  for(let i=0;i<3;i++){
    const offset=starts[i]+pat.length+2;
    const header=decoder.decode(data.slice(offset,offset+400)).split('\r\n\r\n')[0];
    if(!header.includes('name="api.wasm"')) continue;
    const bytes=data.slice(offset+header.length+4,starts[i+1]-2);
    const hash=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)),x=>x.toString(16).padStart(2,'0')).join('');
    if(hash!=='f12e1429825cecec67f19f75058d57da67643a2a6fd452781ec7785d2c84b142') throw Error('Review new release before running');
    const stream=new Blob([bytes]).stream().pipeThrough(new CompressionStream('gzip'));
    const zipped=new Uint8Array(await new Response(stream).arrayBuffer());
    const encoded=(zipped as any).toBase64();
    const parts=Math.ceil(encoded.length/18000);
    if(parts>5||!Number.isInteger(index)||index<0||index>=parts) throw Error('Chunk');
    return {index,parts,version:versions[0].version_id,chunk:encoded.slice(index*18000,(index+1)*18000)};
  }
  throw Error('Missing Wasm');
}

export async function readRelease(execute:(code:string)=>Promise<ObjectData>,database:string){
  let compressed='',version='',parts=1;
  for(let i=0;i<parts;i++){
    const code='async()=>('+releasePart.toString()+')(arg=>cloudflare.request(arg),accountId,'+JSON.stringify(database)+','+i+')';
    const p=await execute(code);
    if(p.index!==i || !Number.isInteger(p.parts)||p.parts<1||p.parts>5||!p.version||
       (i>0&&(version!==p.version||parts!==p.parts)) || typeof p.chunk!=='string' ||
       !/^[A-Za-z0-9+/]{1,18000}={0,2}$/.test(p.chunk)) throw Error('Mixed or incomplete release');
    compressed+=p.chunk;
    parts=p.parts;
    version=p.version;
  }
  return compressed;
}

// Bound an explicitly authorized trial to seven days and one or two UTC slots per day.
export function trialSlot(start:number,intervalHours:number,now:number){
  if(!Number.isSafeInteger(start)||start%3600!==0 || ![12,24].includes(intervalHours) ||
      !Number.isSafeInteger(now)||now<start||now>=start+7*86400) throw Error('Trial inactive');
  const current=start+Math.floor((now-start)/(intervalHours*3600))*intervalHours*3600;
  if(now>=current+3600) throw Error('Outside trial window');
  return {start:current,end:current+3600};
}

// The host supplies an immutable checkout, scoped connectors, and a local preflight.
// Only a bounded trial can reach the writer. A missing trial is a dry run.
type Operator={
  owner:string;team:string;database:string;
  call:(name:string,args:ObjectData)=>Promise<ObjectData>;
  execute:(source:string)=>Promise<ObjectData>;
  validate:(input:{compressed:string;sample:unknown})=>Promise<{inventory:number[];days:number[][]}>;
  queries:{today:string;history:string;d1:string};
  trial?:{start:number;intervalHours:number};
};
export async function operate(host:Operator,sync:typeof import('./refresh').syncOnce){
  const now=()=>Math.floor(Date.now()/1000);
  const slot=host.trial?trialSlot(host.trial.start,host.trial.intervalHours,now()):undefined;
  const compressed=await readRelease(host.execute,host.database);
  let total:number|undefined;
  let errors:number|undefined;
  const result=await sync({
    owner:host.owner,team:host.team,call:host.call,execute:host.execute,queries:host.queries,
    database:slot?host.database:undefined,slot,
    validate:async sample=>{
      const normalized=await host.validate({compressed,sample});
      total=normalized.inventory[19];
      errors=normalized.inventory[20];
      return normalized;
    }
  });
  // This optional read must never turn a confirmed insert into a retry.
  let d1=null;
  try{
    const args=[host.database,host.queries.d1,result.observed];
    const code='async()=>('+readUsage.toString()+')(arg=>cloudflare.request(arg),accountId,...'+JSON.stringify(args)+')';
    d1=await host.execute(code);
  }catch{ /* unavailable telemetry remains unknown */ }
  return {...result,requests:total,errors,d1};
}

// Per-day operational analytics. Return only aggregate row counts, with explicit
// absence when a dataset contains no group. Never project a bill or quota balance.
export async function readUsage(request:RequestFn,account:string,id:string,query:string,observed:number){
  const day=new Date(observed*1000).toISOString().slice(0,10);
  const res=await request({method:'POST',path:'/graphql',body:{query,variables:{accountTag:account,day,id}}});
  const a=res.data?.viewer?.accounts;
  if(res.errors?.length || a?.length!==1 || a[0].accountTag!==account) throw Error('D1 scope');
  const group=(rows:ObjectData[])=>{
    if(!Array.isArray(rows) || rows.length>1) throw Error('Unexpected D1 groups');
    if(rows.length===0) return null;
    const {dimensions,sum}=rows[0];
    if(dimensions?.date!==day || ![sum.rowsRead,sum.rowsWritten,sum.readQueries,sum.writeQueries]
       .every(n=>Number.isSafeInteger(n)&&n>=0)) throw Error('Invalid D1 aggregate');
    return {read:sum.rowsRead,written:sum.rowsWritten};
  };
  const all=group(a[0].all),history=group(a[0].history);
  if(history && (!all || history.read>all.read || history.written>all.written))
    throw Error('D1 totals inconsistent');
  return {day,all,history};
}
