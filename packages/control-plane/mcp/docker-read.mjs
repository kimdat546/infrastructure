// Worker-native, read-only Docker discovery. No create/exec/delete or arbitrary URLs.
const AUTH='https://hub.docker.com/v2/auth/token',BASE='https://public-api.docker.com';
const obj=x=>x!==null&&typeof x==='object'&&!Array.isArray(x);
const secret=x=>typeof x==='string'&&x.length>0&&x.length<=8192&&!/\s/.test(x);
const routes={create:['/v0/sandboxes','post'],inspect:['/v0/sandboxes/{sandbox_id}','get'],exec:['/v0/sandboxes/{sandbox_id}/exec','post'],remove:['/v0/sandboxes/{sandbox_id}','delete']};
const targets=[['openapi','/v0/openapi',8388608],['features','/v0/features',1048576],['identity_evidence','/v0/sandboxes',1048576]];
async function bounded(r,limit){
 const rawLength=r.headers.get('content-length');
 if(rawLength!==null&&(!/^\d+$/.test(rawLength)||Number(rawLength)>limit)){await r.body?.cancel();throw Error('size');}
 if(!r.body)throw Error('body');
 const rd=r.body.getReader();let size=0;const chunks=[];
 try{for(;;){const {done,value}=await rd.read();if(done)break;size+=value.byteLength;if(size>limit){await rd.cancel();throw Error('size')}chunks.push(value)}}finally{rd.releaseLock()}
 const bytes=new Uint8Array(size);let offset=0;for(const c of chunks){bytes.set(c,offset);offset+=c.byteLength}
 return {data:JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes)),bytes};
}
function summarize(key,data){
 if(key==='openapi'){
  if(!obj(data)||!/^3\.[01]\.\d+$/.test(data.openapi)||!obj(data.paths))throw Error('shape');
  return {operations:Object.fromEntries(Object.entries(routes).map(([k,[p,m]])=>{const o=data.paths[p]?.[m];return [k,{present:obj(o),body_present:obj(o?.requestBody),responses:obj(o?.responses)?Object.keys(o.responses).filter(s=>/^[1-5][0-9]{2}$/.test(s)).sort():[]}]})),wire_schema_verified:false};
 }
 if(key==='features'){
  if(!obj(data?.actions))throw Error('shape');
  const c=data.actions['sandbox.create'];const inputs=Array.isArray(c?.inputs)&&c.inputs.every(x=>typeof x==='string')?c.inputs:null;
  return {create_served:typeof c?.served==='boolean'?c.served:null,timeout_input:inputs?inputs.includes('timeout_seconds'):null,on_timeout_input:inputs?inputs.includes('on_timeout'):null,account_permission_verified:false,ttl_delete_verified:false};
 }
 const lists=Array.isArray(data)?[data]:obj(data)?[data.sandboxes,data.items].filter(Array.isArray):[];
 if(lists.length!==1||lists[0].some(x=>!obj(x)))throw Error('shape');
 return {returned_count:lists[0].length,complete:false,account_identity_verified:false};
}
export async function discover({username,pat,approvedReadOnly=false}={}, {fetcher=globalThis.fetch,signalFactory=()=>AbortSignal.timeout(10000)}={}){
 const report={status:'blocked',auth_http_status:null,endpoints:{},account_identity_verified:false,live_mutation_allowed:false};
 if(approvedReadOnly!==true||typeof username!=='string'||!/^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}$/.test(username)||!secret(pat))return report;
 let token;
 try{const r=await fetcher(AUTH,{method:'POST',redirect:'manual',headers:{'Content-Type':'application/json',Accept:'application/json'},body:JSON.stringify({identifier:username,secret:pat}),signal:signalFactory()});report.auth_http_status=r.status;if(r.status!==200||r.redirected){await r.body?.cancel();return report}token=(await bounded(r,65536)).data?.access_token;if(!secret(token))return report}catch{return report}
 report.status='partial';
 for(const [key,path,limit] of targets){
  const e={http_status:null,status:'unavailable',data:null};report.endpoints[key]=e;
  try{const r=await fetcher(BASE+path,{method:'GET',redirect:'manual',headers:{Authorization:'Bearer '+token,Accept:'application/json'},signal:signalFactory()});e.http_status=r.status;if(r.status!==200||r.redirected){await r.body?.cancel();continue}const b=await bounded(r,limit);e.data=summarize(key,b.data);e.status='observed';if(key==='openapi'){e.sha256=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b.bytes)),x=>x.toString(16).padStart(2,'0')).join('');e.bytes=b.bytes.length}}catch{e.data=null;e.status='invalid_or_network_error'}
 }
 return report;
}
