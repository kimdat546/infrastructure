import {test} from 'node:test';
import assert from 'node:assert/strict';
import {loadAccessJwks} from './access-jwks.mjs';
const issuer='https://mock.cloudflareaccess.com';
const sample={keys:[{kid:'k',kty:'RSA',n:'mock',e:'AQAB'}]};
test('trusted issuer only and fixed public URL',async()=>{let calls=0;const fetcher=async(u,o)=>{calls++;assert.equal(u,issuer+'/cdn-cgi/access/certs');assert.equal(o.method,'GET');assert.equal(o.redirect,'manual');return Response.json(sample);};assert.deepEqual(await loadAccessJwks(issuer,fetcher),sample);for(const bad of ['http://mock.cloudflareaccess.com','https://mock.cloudflareaccess.com.evil.test','https://mock.cloudflareaccess.com/path','https://evil.test'])assert.equal(await loadAccessJwks(bad,fetcher),null);assert.equal(calls,1);});
test('reject errors, malformed and oversized payloads, private keys',async()=>{for(const make of [()=>new Response('',{status:503}),()=>new Response('bad json'),()=>new Response('x'.repeat(65537)),()=>Response.json({keys:[]}),()=>Response.json({keys:[{...sample.keys[0],d:'private'}]}),()=>Response.json({keys:Array(17).fill(sample.keys[0])})])assert.equal(await loadAccessJwks(issuer,async()=>make()),null);assert.equal(await loadAccessJwks(issuer,async()=>{throw Error('network')}),null);});

test('manual redirects are rejected without a second request',async()=>{for(const status of [301,302,303,307,308]){let calls=0;assert.equal(await loadAccessJwks(issuer,async(u,o)=>{calls++;assert.equal(o.redirect,'manual');return new Response(JSON.stringify(sample),{status,headers:{Location:'https://other.example/keys'}})}),null);assert.equal(calls,1);}});
test('reject followed responses and non-200 successful statuses',async()=>{const followed=Response.json(sample);Object.defineProperty(followed,'redirected',{value:true});assert.equal(await loadAccessJwks(issuer,async()=>followed),null);assert.equal(await loadAccessJwks(issuer,async()=>Response.json(sample,{status:206})),null);});
