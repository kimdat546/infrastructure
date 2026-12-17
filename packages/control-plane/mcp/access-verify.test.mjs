import {test} from 'node:test';
import assert from 'node:assert/strict';
import {verifyAccessAssertion} from './access-verify.mjs';
globalThis.fetch=()=>{throw Error('network denied')};
const now=100000;
const {privateKey,publicKey}=await crypto.subtle.generateKey({name:'RSASSA-PKCS1-v1_5',modulusLength:2048,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},true,['sign','verify']);
const jwk={...await crypto.subtle.exportKey('jwk',publicKey),kid:'mock-key',alg:'RS256',use:'sig'};
const cfg={issuer:'https://mock.cloudflareaccess.com',audience:'a'.repeat(64),ownerEmail:'owner@example.test',jwks:{keys:[jwk]}};
const header={alg:'RS256',typ:'JWT',kid:jwk.kid};
const claims={iss:cfg.issuer,aud:[cfg.audience],email:cfg.ownerEmail,sub:'mock-user-id',type:'app',iat:now-10,nbf:now-10,exp:now+300};
const b64=v=>Buffer.from(JSON.stringify(v)).toString('base64url');
async function sign(c=claims,h=header){const body=b64(h)+'.'+b64(c);return body+'.'+Buffer.from(await crypto.subtle.sign('RSASSA-PKCS1-v1_5',privateKey,new TextEncoder().encode(body))).toString('base64url');}
test('signed Access app assertion maps to read scope',async()=>assert.deepEqual(await verifyAccessAssertion(await sign(),cfg,now),{subject:cfg.ownerEmail,scopes:['infra:read']}));
for(const [name,patch] of Object.entries({wrong_issuer:{iss:'https://other.cloudflareaccess.com'},wrong_audience:{aud:['b'.repeat(64)]},multiple_audiences:{aud:[cfg.audience,'b'.repeat(64)]},wrong_owner:{email:'other@example.test'},org_token:{type:'org'},service_token:{common_name:'service',sub:''},empty_sub:{sub:''},expired:{exp:now},future:{iat:now+1},not_before:{nbf:now+1},long_lived:{exp:now+1000},missing_nbf:{nbf:undefined}}))test('reject '+name,async()=>assert.equal(await verifyAccessAssertion(await sign({...claims,...patch}),cfg,now),null));
for(const [name,patch] of Object.entries({algorithm:{alg:'none'},wrong_type:{typ:'at+jwt'},remote_key:{jku:'https://other.example'},unknown_kid:{kid:'other'}}))test('reject '+name,async()=>assert.equal(await verifyAccessAssertion(await sign(claims,{...header,...patch}),cfg,now),null));
test('reject altered token and opaque bearer',async()=>{const t=await sign();const [h,p,s]=t.split('.');assert.equal(await verifyAccessAssertion(h+'.'+b64({...claims,sub:'forged'})+'.'+s,cfg,now),null);assert.equal(await verifyAccessAssertion('Bearer opaque',cfg,now),null);});
test('reject missing config, duplicate key, private key',async()=>{const t=await sign();assert.equal(await verifyAccessAssertion(t,{},now),null);assert.equal(await verifyAccessAssertion(t,{...cfg,jwks:{keys:[jwk,jwk]}},now),null);assert.equal(await verifyAccessAssertion(t,{...cfg,jwks:{keys:[{...jwk,d:'x'}]}},now),null);});

import {diagnoseAccessAssertion} from './access-verify.mjs';
test('diagnostic uses fixed reason codes and retains denial',async()=>{
 const token=await sign(); const [h,p,s]=token.split('.');
 const cases=[[token,{...cfg,jwks:null},'configuration_or_jwks'],[null,cfg,'assertion_size_or_missing'],['opaque',cfg,'assertion_format'],[await sign(claims,{...header,alg:'none'}),cfg,'header_policy'],[await sign(claims,{...header,kid:'unknown'}),cfg,'key_selection'],[token,{...cfg,jwks:{keys:[{...jwk,d:'private'}]}},'key_policy'],[token,{...cfg,jwks:{keys:[{...jwk,e:'AA'}]}},'key_parameters'],[h+'.'+b64({...claims,sub:'forged'})+'.'+s,cfg,'signature'],[await sign({...claims,email:'other@example.test'}),cfg,'identity_claims'],[await sign({...claims,exp:now}),cfg,'time_claims'],['!.!.!',cfg,'parse_or_crypto']];
 for(const [t,c,reason] of cases){assert.deepEqual(await diagnoseAccessAssertion(t,c,now),{identity:null,reason});assert.equal(await verifyAccessAssertion(t,c,now),null);}
 assert.deepEqual(await diagnoseAccessAssertion(token,cfg,now),{identity:{subject:cfg.ownerEmail,scopes:['infra:read']},reason:null});
});
