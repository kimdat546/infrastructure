import {test} from 'node:test';
import assert from 'node:assert/strict';
import {verifyAccessToken} from './oauth-verify.mjs';
const now=100000;
const {privateKey,publicKey}=await crypto.subtle.generateKey({name:'RSASSA-PKCS1-v1_5',modulusLength:2048,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},true,['sign','verify']);
const jwk={...await crypto.subtle.exportKey('jwk',publicKey),kid:'mock-key',alg:'RS256',use:'sig'};
const cfg={issuer:'https://issuer.example',audience:'https://resource.example/mcp',owner:'owner',jwks:{keys:[jwk]}};
const header={alg:'RS256',typ:'at+jwt',kid:'mock-key'};
const claims={iss:cfg.issuer,aud:cfg.audience,sub:cfg.owner,client_id:'mock-client',jti:'mock-id',iat:now-10,exp:now+300,scope:'infra:read infra:write'};
const b64=x=>Buffer.from(JSON.stringify(x)).toString('base64url');
async function sign(c=claims,h=header){const body=b64(h)+'.'+b64(c);const sig=await crypto.subtle.sign('RSASSA-PKCS1-v1_5',privateKey,new TextEncoder().encode(body));return 'Bearer '+body+'.'+Buffer.from(sig).toString('base64url');}
test('real signed token gives read scope only',async()=>assert.deepEqual(await verifyAccessToken(await sign(),cfg,now),{subject:'owner',scopes:['infra:read']}));
for(const [name,patch] of Object.entries({issuer:{iss:'https://wrong.example'},audience:{aud:'https://wrong.example/mcp'},owner:{sub:'other'},expired:{exp:now},future:{iat:now+1},long_lived:{exp:now+1000},not_before:{nbf:now+1},scope:{scope:'infra:write'},id_token:{client_id:undefined},missing_jti:{jti:undefined}}))test('reject '+name,async()=>assert.equal(await verifyAccessToken(await sign({...claims,...patch}),cfg,now),null));
for(const [name,patch] of Object.entries({algorithm:{alg:'none'},type:{typ:'JWT'},key_url:{jku:'https://wrong.example'},unknown_key:{kid:'other'}}))test('reject '+name,async()=>assert.equal(await verifyAccessToken(await sign(claims,{...header,...patch}),cfg,now),null));
test('reject altered signature or payload',async()=>{const t=await sign();const [h,p,s]=t.split('.');assert.equal(await verifyAccessToken(h+'.'+b64({...claims,sub:'attacker'})+'.'+s,cfg,now),null);assert.equal(await verifyAccessToken(h+'.'+p+'.'+(s[0]==='A'?'B':'A')+s.slice(1),cfg,now),null);});
test('reject duplicate key and missing configuration',async()=>{const t=await sign();assert.equal(await verifyAccessToken(t,{...cfg,jwks:{keys:[jwk,jwk]}},now),null);assert.equal(await verifyAccessToken(t,{},now),null);assert.equal(await verifyAccessToken(null,cfg,now),null);});
