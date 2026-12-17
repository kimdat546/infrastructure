// Read-only transport candidate; not a complete MCP SDK or OAuth server.
// No outbound HTTP or Docker credentials are used by this Worker.
import {verifyAccessToken} from './oauth-verify.mjs';
import {diagnoseAccessAssertion} from './access-verify.mjs';
import {loadAccessJwks} from './access-jwks.mjs';
import {publicStatus} from './read-tools.mjs';
const VERSION='2025-11-25', MAX_BODY=16384;
const META='/.well-known/oauth-protected-resource/mcp';
const obj=x=>x!==null&&typeof x==='object'&&!Array.isArray(x);
function exactHttps(s){try{const u=new URL(s);return typeof s==='string'&&s.length<=2048&&u.protocol==='https:'&&!u.username&&!u.password&&!u.search&&!u.hash&&u.href===s&&!/[\s"\\]/.test(s)?u:null}catch{return null}}
function configuration(env){
  if(env?.MCP_READ_ENABLED!=='true')return null;
  const mode=env.MCP_AUTH_MODE??'rfc9068';
  if(!['rfc9068','cloudflare_access'].includes(mode))return null;
  const resource=exactHttps(env.MCP_RESOURCE_URL),issuer=exactHttps(mode==='cloudflare_access'?env.MCP_ISSUER+'/':env.MCP_ISSUER);
  if(!resource||resource.pathname!=='/mcp'||!issuer||typeof env.OWNER_SUBJECT!=='string'||!env.OWNER_SUBJECT||env.OWNER_SUBJECT.length>2048)return null;
  try{
    const remote=mode==='cloudflare_access'&&env.MCP_ACCESS_JWKS_MODE==='remote';
    let jwks=null;
    if(!remote){
      if(typeof env.MCP_PUBLIC_JWKS!=='string'||env.MCP_PUBLIC_JWKS.length>32768)return null;
      jwks=JSON.parse(env.MCP_PUBLIC_JWKS);
      if(!Array.isArray(jwks?.keys)||!jwks.keys.length||jwks.keys.length>16||jwks.keys.some(k=>!obj(k)||Object.hasOwn(k,'d')))return null;
    }
    if(mode==='cloudflare_access'){
      if(!/^https:\/\/[a-z0-9-]+\.cloudflareaccess\.com$/.test(env.MCP_ISSUER)||!(/^[a-f0-9]{64}$/.test(env.MCP_ACCESS_AUD??''))||!env.OWNER_SUBJECT.includes('@'))return null;
      return {mode,resource,issuer:env.MCP_ISSUER,audience:env.MCP_ACCESS_AUD,owner:env.OWNER_SUBJECT,ownerEmail:env.OWNER_SUBJECT,jwks,remote};
    }
    return {mode,resource,issuer:issuer.href,audience:resource.href,owner:env.OWNER_SUBJECT,jwks};
  }catch{return null}
}
function response(body,status=200,headers={}){
  return new Response(body===null?null:JSON.stringify(body),{status,headers:{'Cache-Control':'no-store','X-Content-Type-Options':'nosniff',...(body===null?{}:{'Content-Type':'application/json; charset=utf-8'}),...headers}});
}
const rpc=(id,result)=>response({jsonrpc:'2.0',id,result});
const error=(id,code,message,status=200)=>response({jsonrpc:'2.0',id,error:{code,message}},status);
async function bounded(req){
  const length=req.headers.get('content-length');
  if(length!==null&&(!/^\d+$/.test(length)||Number(length)>MAX_BODY))throw Error('size');
  if(!req.body)throw Error('body');
  const r=req.body.getReader();let size=0;const chunks=[];
  try{for(;;){const {done,value}=await r.read();if(done)break;size+=value.byteLength;if(size>MAX_BODY){await r.cancel();throw Error('size')}chunks.push(value)}}finally{r.releaseLock()}
  const bytes=new Uint8Array(size);let offset=0;for(const c of chunks){bytes.set(c,offset);offset+=c.byteLength}
  return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
}
const tools=['get_system_status','docker_discovery_summary'].map(name=>({name,description:name==='get_system_status'?'Read development builder configuration; execution remains disabled.':'Report that Docker discovery is disabled in this transport candidate.',inputSchema:{type:'object',properties:{},additionalProperties:false},annotations:{readOnlyHint:true,destructiveHint:false,openWorldHint:false},securitySchemes:[{type:'oauth2',scopes:['infra:read']}]}));
export async function handleRequest(req,env,now=Math.floor(Date.now()/1000)){
  const cfg=configuration(env);
  if(!cfg)return response({error:'not_configured'},503);
  const url=new URL(req.url), origin=req.headers.get('origin');
  if(url.origin!==cfg.resource.origin||(origin!==null&&origin!==cfg.resource.origin))return response({error:'forbidden'},403);
  if(url.search||url.hash)return response({error:'not_found'},404);
  if(cfg.mode==='rfc9068'&&url.pathname===META&&req.method==='GET')return response({resource:cfg.audience,authorization_servers:[cfg.issuer],scopes_supported:['infra:read'],bearer_methods_supported:['header']});
  if(url.pathname!=='/mcp')return response({error:'not_found'},404);
  const assertion=req.headers.get('cf-access-jwt-assertion');
  if(cfg.remote&&assertion&&assertion.length<=16384&&/^[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/.test(assertion))cfg.jwks=await loadAccessJwks(cfg.issuer);
  const diagnostic=cfg.mode==='cloudflare_access'?await diagnoseAccessAssertion(assertion,cfg,now):null;
  const identity=diagnostic?diagnostic.identity:await verifyAccessToken(req.headers.get('authorization'),cfg,now);
  if(diagnostic&&!identity&&env.MCP_AUTH_DIAGNOSTICS==='true'){
    const allowed=['configuration_or_jwks','assertion_size_or_missing','assertion_format','header_policy','key_selection','key_policy','key_parameters','signature','identity_claims','time_claims','parse_or_crypto'];
    const reason=allowed.includes(diagnostic.reason)?diagnostic.reason:'unknown';
    try{console.warn('infra_mcp_auth_rejected:'+reason)}catch{}
  }
  if(!identity)return cfg.mode==='cloudflare_access'?response({error:'unauthorized'},401,{'WWW-Authenticate':'Bearer error="invalid_token"'}):response({error:'unauthorized'},401,{'WWW-Authenticate':'Bearer resource_metadata="'+cfg.resource.origin+META+'", scope="infra:read"'});
  if(req.method!=='POST')return response(null,405,{Allow:'POST'});
  if(req.headers.has('mcp-session-id'))return response({error:'sessions_unsupported'},400);
  const version=req.headers.get('mcp-protocol-version');
  if(version!==null&&version!==VERSION)return response({error:'unsupported_protocol'},400);
  if(req.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='application/json')return response({error:'unsupported_media'},415);
  const accept=(req.headers.get('accept')??'').toLowerCase().split(',').map(x=>x.split(';')[0].trim());
  if(!accept.includes('application/json')||!accept.includes('text/event-stream'))return response({error:'not_acceptable'},406);
  let msg;try{msg=await bounded(req)}catch(e){return e.message==='size'?response({error:'too_large'},413):error(null,-32700,'Parse error',400)}
  if(!obj(msg)||msg.jsonrpc!=='2.0'||typeof msg.method!=='string')return error(null,-32600,'Invalid Request',400);
  const hasId=Object.hasOwn(msg,'id'),id=msg.id;
  if(!hasId)return msg.method.startsWith('notifications/')?response(null,202):error(null,-32600,'Invalid Request',400);
  if(!(Number.isSafeInteger(id)||(typeof id==='string'&&id.length<=128)))return error(null,-32600,'Invalid Request',400);
  if(msg.method==='initialize'){
    if(!obj(msg.params)||typeof msg.params.protocolVersion!=='string')return error(id,-32602,'Invalid params');
    return rpc(id,{protocolVersion:VERSION,capabilities:{tools:{listChanged:false}},serverInfo:{name:'infrastructure-mcp',version:'0.1.0'}});
  }
  if(version!==VERSION)return response({error:'protocol_header_required'},400);
  if(msg.method==='ping')return rpc(id,{});
  if(msg.method==='tools/list'){
    if(msg.params!==undefined&&(!obj(msg.params)||Object.keys(msg.params).length))return error(id,-32602,'Invalid params');
    return rpc(id,{tools:cfg.mode==='cloudflare_access'?tools.map(t=>({...t,securitySchemes:[{type:'oauth2',scopes:[]}]})):tools});
  }
  if(msg.method==='tools/call'){
    const p=msg.params;
    if(!obj(p)||!tools.some(t=>t.name===p.name)||Object.keys(p).some(k=>!['name','arguments','_meta'].includes(k))||(p.arguments!==undefined&&(!obj(p.arguments)||Object.keys(p.arguments).length)))return error(id,-32602,'Invalid params');
    const result=p.name==='get_system_status'?publicStatus(identity,cfg.owner):{error:'discovery_disabled',execution_enabled:false};
    return rpc(id,{content:[{type:'text',text:JSON.stringify(result)}],isError:!!result.error});
  }
  return error(id,-32601,'Method not found');
}
export default {fetch(request,env){return handleRequest(request,env)}};
