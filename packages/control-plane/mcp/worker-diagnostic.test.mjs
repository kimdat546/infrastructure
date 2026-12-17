import {test} from 'node:test';
import assert from 'node:assert/strict';
import {handleRequest as baseline} from './worker-baseline.mjs';
import {handleRequest as diagnostic} from './worker-diagnostic.mjs';
const now=100000,url='https://worker.example/mcp';
const {privateKey,publicKey}=await crypto.subtle.generateKey({name:'RSASSA-PKCS1-v1_5',modulusLength:2048,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},true,['sign','verify']);
const jwk={...await crypto.subtle.exportKey('jwk',publicKey),kid:'mock-key',alg:'RS256',use:'sig'};
const env={MCP_READ_ENABLED:'true',MCP_AUTH_MODE:'cloudflare_access',MCP_RESOURCE_URL:url,MCP_ISSUER:'https://mock.cloudflareaccess.com',MCP_ACCESS_AUD:'a'.repeat(64),OWNER_SUBJECT:'owner@example.test',MCP_PUBLIC_JWKS:JSON.stringify({keys:[jwk]}),DOCKER_READ_ENABLED:'true',DOCKER_DISCOVERY_ENABLED:'true',DOCKER_SANDBOX_PAT:'mock-secret',DOCKER_SANDBOX_USERNAME:'mock-user'};
const claims={iss:env.MCP_ISSUER,aud:[env.MCP_ACCESS_AUD],email:env.OWNER_SUBJECT,sub:'mock-user-id',type:'app',iat:now-10,nbf:now-10,exp:now+300};
const b64=v=>Buffer.from(JSON.stringify(v)).toString('base64url');
async function sign(c=claims,h={alg:'RS256',typ:'JWT',kid:jwk.kid}){const body=b64(h)+'.'+b64(c);return body+'.'+Buffer.from(await crypto.subtle.sign('RSASSA-PKCS1-v1_5',privateKey,new TextEncoder().encode(body))).toString('base64url');}
const valid=await sign();
const msg=(method,params)=>({jsonrpc:'2.0',id:1,method,params});
function request(token=valid,body=msg('tools/list'),headers={},method='POST',target=url){return new Request(target,{method,headers:{'Content-Type':'application/json','Accept':'application/json, text/event-stream','MCP-Protocol-Version':'2025-11-25','Cf-Access-Jwt-Assertion':token,...headers},...(method==='POST'?{body:JSON.stringify(body)}:{})})}
async function snapshot(r){return {status:r.status,headers:[...r.headers],body:await r.text()}}
const originalWarn=console.warn;
const logs=[];
console.warn=(...args)=>logs.push(args);
globalThis.fetch=()=>{throw Error('network denied')};
async function compare({token=valid,body=msg('tools/list'),bindings=env,headers={},method='POST',target=url,expected=[]}={}){
 logs.length=0;const before=await snapshot(await baseline(request(token,body,headers,method,target),bindings,now));
 const after=await snapshot(await diagnostic(request(token,body,headers,method,target),{...bindings,MCP_AUTH_DIAGNOSTICS:'true'},now));
 assert.deepEqual(after,before);assert.deepEqual(logs,expected.map(x=>['infra_mcp_auth_rejected:'+x]));
 assert.ok(!JSON.stringify(logs).includes(valid)&&!JSON.stringify(logs).includes(env.OWNER_SUBJECT)&&!JSON.stringify(logs).includes('mock-secret'));
 return after;
}
test('signed owner initialize, list, ping, status, disabled Docker, write denial are unchanged',async()=>{for(const [method,params] of [['initialize',{protocolVersion:'2025-11-25'}],['tools/list',undefined],['ping',undefined],['tools/call',{name:'get_system_status'}],['tools/call',{name:'docker_discovery_summary'}],['tools/call',{name:'create_builder'}]]){const r=await compare({body:msg(method,params)});assert.equal(r.status,200);if(params?.name==='docker_discovery_summary')assert.match(r.body,/discovery_disabled/);}});
test('invalid owner, audience and time deny with fixed reason only',async()=>{for(const [patch,reason] of [[{email:'other@example.test'},'identity_claims'],[{aud:['b'.repeat(64)]},'identity_claims'],[{exp:now},'time_claims'],[{nbf:undefined},'time_claims']])assert.equal((await compare({token:await sign({...claims,...patch}),expected:[reason]})).status,401)});
test('bad signature, wrong kid and malformed assertions remain denied',async()=>{const [h,p,s]=valid.split('.');for(const [token,reason] of [[h+'.'+b64({...claims,sub:'forged'})+'.'+s,'signature'],[await sign(claims,{alg:'RS256',typ:'JWT',kid:'wrong'}),'key_selection'],['opaque','assertion_format'],['','assertion_format']])assert.equal((await compare({token,expected:[reason]})).status,401)});
test('remote JWKS failure stays denied, only fixed code logged',async()=>{const bindings={...env,MCP_ACCESS_JWKS_MODE:'remote',MCP_PUBLIC_JWKS:undefined};assert.equal((await compare({bindings,expected:['configuration_or_jwks']})).status,401);const old=globalThis.fetch;try{globalThis.fetch=async (u,o)=>{assert.equal(u,env.MCP_ISSUER+'/cdn-cgi/access/certs');assert.deepEqual(o.headers,{Accept:'application/json'});return Response.json({keys:[jwk]})};assert.equal((await compare({bindings})).status,200)}finally{globalThis.fetch=old}});
test('diagnostics off by default or nonliteral flag',async()=>{for(const flag of [undefined,'false',true,'TRUE']){logs.length=0;const r=await diagnostic(request('opaque'),{...env,MCP_AUTH_DIAGNOSTICS:flag},now);assert.equal(r.status,401);assert.deepEqual(logs,[])}});
test('no logs when config, host, origin, method or protocol rejected elsewhere',async()=>{for(const options of [{bindings:{...env,MCP_READ_ENABLED:'false'}},{target:'https://other.example/mcp'},{headers:{Origin:'https://other.example'}},{method:'GET'},{headers:{'MCP-Protocol-Version':'wrong'}}])await compare(options)});
test('logger failure never changes denial',async()=>{console.warn=()=>{throw Error('log failure')};try{assert.equal((await diagnostic(request('opaque'),{...env,MCP_AUTH_DIAGNOSTICS:'true'},now)).status,401)}finally{console.warn=(...args)=>logs.push(args)}});
