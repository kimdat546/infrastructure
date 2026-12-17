import {test} from 'node:test';
import assert from 'node:assert/strict';
import {handleRequest} from './worker.mjs';
globalThis.fetch=()=>{throw Error('network denied')};
const now=100000,url='https://worker.example/mcp';
const {privateKey,publicKey}=await crypto.subtle.generateKey({name:'RSASSA-PKCS1-v1_5',modulusLength:2048,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},true,['sign','verify']);
const jwk={...await crypto.subtle.exportKey('jwk',publicKey),kid:'mock-key',alg:'RS256',use:'sig'};
const env={MCP_READ_ENABLED:'true',MCP_AUTH_MODE:'cloudflare_access',MCP_RESOURCE_URL:url,MCP_ISSUER:'https://mock.cloudflareaccess.com',MCP_ACCESS_AUD:'a'.repeat(64),OWNER_SUBJECT:'owner@example.test',MCP_PUBLIC_JWKS:JSON.stringify({keys:[jwk]}),DOCKER_READ_ENABLED:'true',DOCKER_SANDBOX_PAT:'mock-secret'};
const header={alg:'RS256',typ:'JWT',kid:jwk.kid};
const claims={iss:env.MCP_ISSUER,aud:[env.MCP_ACCESS_AUD],email:env.OWNER_SUBJECT,sub:'mock-user-id',type:'app',iat:now-10,nbf:now-10,exp:now+300};
const b64=v=>Buffer.from(JSON.stringify(v)).toString('base64url');
async function sign(c=claims,h=header){const body=b64(h)+'.'+b64(c);return body+'.'+Buffer.from(await crypto.subtle.sign('RSASSA-PKCS1-v1_5',privateKey,new TextEncoder().encode(body))).toString('base64url');}
const assertion=await sign();
const msg=(method,params)=>({jsonrpc:'2.0',id:1,method,params});
function call(body=msg('tools/list'),{headers={},bindings=env,target=url,method='POST'}={}){return handleRequest(new Request(target,{method,headers:{'Content-Type':'application/json','Accept':'application/json, text/event-stream','MCP-Protocol-Version':'2025-11-25','Cf-Access-Jwt-Assertion':assertion,...headers},...(method==='POST'?{body:JSON.stringify(body)}:{})}),bindings,now);}
test('Access signed owner can list read-only tools',async()=>{const r=await call();assert.equal(r.status,200);const t=(await r.json()).result.tools;assert.deepEqual(t.map(x=>x.name),['get_system_status','docker_discovery_summary']);assert.ok(t.every(x=>x.annotations.readOnlyHint&&x.securitySchemes[0].scopes.length===0));});
test('status locked, discovery disabled, write call rejected',async()=>{const s=await (await call(msg('tools/call',{name:'get_system_status'}))).json();assert.equal(JSON.parse(s.result.content[0].text).execution_enabled,false);const d=await (await call(msg('tools/call',{name:'docker_discovery_summary'}))).json();assert.equal(d.result.isError,true);assert.equal(JSON.parse(d.result.content[0].text).error,'discovery_disabled');assert.equal((await (await call(msg('tools/call',{name:'create_builder'}))).json()).error.code,-32602);});
test('no assertion: opaque bearer and spoofed email cannot authenticate',async()=>assert.equal((await call(undefined,{headers:{'Cf-Access-Jwt-Assertion':'','Authorization':'Bearer opaque','Cf-Access-Authenticated-User-Email':env.OWNER_SUBJECT}})).status,401));
test('wrong signed identity rejected',async()=>assert.equal((await call(undefined,{headers:{'Cf-Access-Jwt-Assertion':await sign({...claims,email:'other@example.test'})}})).status,401));
test('wrong Access audience rejected',async()=>assert.equal((await call(undefined,{headers:{'Cf-Access-Jwt-Assertion':await sign({...claims,aud:['b'.repeat(64)]})}})).status,401));
test('managed OAuth metadata is left to Access, not generated locally',async()=>assert.equal((await call(undefined,{target:'https://worker.example/.well-known/oauth-protected-resource/mcp',method:'GET'})).status,404));
test('wrong mode, missing audience, disabled flag fail closed',async()=>{for(const patch of [{MCP_AUTH_MODE:'unknown'},{MCP_ACCESS_AUD:''},{MCP_READ_ENABLED:'false'}])assert.equal((await call(undefined,{bindings:{...env,...patch}})).status,503);});
test('reject wrong host despite valid assertion',async()=>assert.equal((await call(undefined,{target:'https://other.example/mcp'})).status,403));
test('remote JWKS mode uses only configured issuer, never forwards authorization',async()=>{const prior=globalThis.fetch;let calls=0;try{globalThis.fetch=async(u,opts)=>{calls++;assert.equal(u,env.MCP_ISSUER+'/cdn-cgi/access/certs');assert.equal(opts.redirect,'manual');assert.deepEqual(opts.headers,{Accept:'application/json'});return Response.json({keys:[jwk]});};const bindings={...env,MCP_ACCESS_JWKS_MODE:'remote',MCP_PUBLIC_JWKS:undefined};assert.equal((await call(undefined,{bindings})).status,200);assert.equal(calls,1);assert.equal((await call(undefined,{bindings,headers:{'Cf-Access-Jwt-Assertion':''}})).status,401);assert.equal(calls,1);globalThis.fetch=async()=>new Response('unavailable',{status:503});assert.equal((await call(undefined,{bindings})).status,401);}finally{globalThis.fetch=prior;}});

test('Docker discovery uses both gates, authenticated owner and configured secrets',async()=>{
 const prior=globalThis.fetch;let calls=0;
 const bindings={...env,DOCKER_DISCOVERY_ENABLED:'true',DOCKER_SANDBOX_USERNAME:'mock-user'};
 const request=msg('tools/call',{name:'docker_discovery_summary'});
 try{
  const expected=['https://hub.docker.com/v2/auth/token','https://public-api.docker.com/v0/openapi','https://public-api.docker.com/v0/features','https://public-api.docker.com/v0/sandboxes'];
  const fixtures=[{access_token:'mock-token'},{openapi:'3.1.0',paths:{}},{actions:{}},{sandboxes:[{id:'private-id'}]}];
  globalThis.fetch=async(url,opts)=>{assert.equal(url,expected[calls]);assert.equal(opts.method,calls===0?'POST':'GET');return Response.json(fixtures[calls++])};
  assert.equal((await call(request,{bindings,headers:{'Cf-Access-Jwt-Assertion':''}})).status,401);
  for(const patch of [{DOCKER_DISCOVERY_ENABLED:'false'},{DOCKER_READ_ENABLED:'false'},{DOCKER_SANDBOX_USERNAME:undefined}]){
   const d=await (await call(request,{bindings:{...bindings,...patch}})).json();assert.equal(d.result.isError,true);
  }
  assert.equal(calls,0);
  const d=await (await call(request,{bindings})).json();
  assert.equal(calls,4);const result=JSON.parse(d.result.content[0].text);
  assert.equal(result.returned_count,1);assert.equal(result.execution_enabled,false);assert.equal(result.account_identity_verified,false);
  assert.ok(!JSON.stringify(d).includes('mock-token')&&!JSON.stringify(d).includes('private-id')&&!JSON.stringify(d).includes('mock-secret'));
 }finally{globalThis.fetch=prior;}
});
