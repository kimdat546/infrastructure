import {test} from 'node:test';
import assert from 'node:assert/strict';
import {handleRequest} from './worker.mjs';
globalThis.fetch=()=>{throw Error('network_denied')};
const now=100000,url='https://worker.example/mcp';
const {privateKey,publicKey}=await crypto.subtle.generateKey({name:'RSASSA-PKCS1-v1_5',modulusLength:2048,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},true,['sign','verify']);
const jwk={...await crypto.subtle.exportKey('jwk',publicKey),kid:'test-key',alg:'RS256',use:'sig'};
const env={MCP_READ_ENABLED:'true',MCP_RESOURCE_URL:url,MCP_ISSUER:'https://issuer.example/',OWNER_SUBJECT:'owner',MCP_PUBLIC_JWKS:JSON.stringify({keys:[jwk]}),DOCKER_READ_ENABLED:'true',DOCKER_SANDBOX_PAT:'fake-secret-never-used'};
const b64=x=>Buffer.from(JSON.stringify(x)).toString('base64url');
async function token(patch={}){
  const body=b64({alg:'RS256',typ:'at+jwt',kid:jwk.kid})+'.'+b64({iss:env.MCP_ISSUER,aud:url,sub:env.OWNER_SUBJECT,client_id:'mock-client',jti:'mock-id',iat:now-1,exp:now+30,scope:'infra:read',...patch});
  return 'Bearer '+body+'.'+Buffer.from(await crypto.subtle.sign('RSASSA-PKCS1-v1_5',privateKey,new TextEncoder().encode(body))).toString('base64url');
}
const auth=await token(),msg=(method,params)=>({jsonrpc:'2.0',id:1,method,params});
function req(body=msg('tools/list'),opts={}){
  const {method='POST',headers={},target=url}=opts;
  return new Request(target,{method,headers:{'Content-Type':'application/json','Accept':'application/json, text/event-stream','MCP-Protocol-Version':'2025-11-25','Authorization':auth,...headers},...(method==='POST'?{body:typeof body==='string'?body:JSON.stringify(body)}:{})});
}
const call=async(body,opts,bindings=env)=>handleRequest(req(body,opts),bindings,now);
test('default disabled even with valid token',async()=>assert.equal((await call(undefined,undefined,{})).status,503));
test('resource metadata matches configured issuer and audience',async()=>{const r=await call(undefined,{method:'GET',target:'https://worker.example/.well-known/oauth-protected-resource/mcp',headers:{Authorization:''}});assert.equal(r.status,200);assert.deepEqual(await r.json(),{resource:url,authorization_servers:[env.MCP_ISSUER],scopes_supported:['infra:read'],bearer_methods_supported:['header']})});
test('anonymous challenge before dispatch',async()=>{const r=await call(undefined,{headers:{Authorization:''}});assert.equal(r.status,401);assert.match(r.headers.get('www-authenticate'),/resource_metadata="https:\/\/worker.example\/\.well-known\/oauth-protected-resource\/mcp"/)});
test('wrong owner and scope rejected despite valid signatures',async()=>{for(const patch of [{sub:'other'},{scope:'infra:write'},{aud:'https://wrong.example/mcp'}])assert.equal((await call(undefined,{headers:{Authorization:await token(patch)}})).status,401)});
test('reject wrong host origin and query',async()=>{assert.equal((await call(undefined,{target:'https://other.example/mcp'})).status,403);assert.equal((await call(undefined,{headers:{Origin:'https://other.example'}})).status,403);assert.equal((await call(undefined,{target:url+'?token=x'})).status,404)});
test('initialize notification and ping',async()=>{const r=await call(msg('initialize',{protocolVersion:'2025-11-25'}));assert.equal((await r.json()).result.protocolVersion,'2025-11-25');assert.equal((await call({jsonrpc:'2.0',method:'notifications/initialized'})).status,202);assert.deepEqual((await (await call(msg('ping'))).json()).result,{})});
test('tool list only contains two read-only tools',async()=>{const r=await (await call()).json();assert.deepEqual(r.result.tools.map(x=>x.name),['get_system_status','docker_discovery_summary']);assert.ok(r.result.tools.every(t=>t.annotations.readOnlyHint&&t.securitySchemes[0].scopes[0]==='infra:read'))});
test('status locked and discovery hard-disabled even when flag is true',async()=>{const r=await (await call(msg('tools/call',{name:'get_system_status'}))).json();assert.equal(JSON.parse(r.result.content[0].text).execution_enabled,false);const d=await (await call(msg('tools/call',{name:'docker_discovery_summary'}))).json();assert.equal(d.result.isError,true);assert.deepEqual(JSON.parse(d.result.content[0].text),{error:'discovery_disabled',execution_enabled:false});assert.ok(!JSON.stringify(d).includes(env.DOCKER_SANDBOX_PAT))});
test('reject write tools and caller identity arguments',async()=>{for(const params of [{name:'create_builder'},{name:'get_system_status',arguments:{subject:'owner'}},{name:'get_system_status',subject:'owner'}])assert.equal((await (await call(msg('tools/call',params))).json()).error.code,-32602)});
test('reject GET DELETE sessions and wrong version',async()=>{for(const method of ['GET','DELETE'])assert.equal((await call(undefined,{method})).status,405);assert.equal((await call(undefined,{headers:{'MCP-Session-Id':'x'}})).status,400);assert.equal((await call(undefined,{headers:{'MCP-Protocol-Version':'2026-07-28'}})).status,400)});
test('reject wrong media types and oversized request',async()=>{assert.equal((await call(undefined,{headers:{'Content-Type':'text/plain'}})).status,415);assert.equal((await call(undefined,{headers:{Accept:'application/json'}})).status,406);assert.equal((await call('x'.repeat(16385))).status,413)});
test('reject invalid JSON RPC and unknown method',async()=>{assert.equal((await (await call('{')).json()).error.code,-32700);assert.equal((await (await call([])).json()).error.code,-32600);assert.equal((await (await call(msg('exec'))).json()).error.code,-32601)});
