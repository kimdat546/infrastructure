import {test} from 'node:test';
import assert from 'node:assert/strict';
import {loadAccessJwks} from './access-jwks.mjs';
const issuer='https://mock.cloudflareaccess.com';
const sample={keys:[{kid:'k',kty:'RSA',n:'mock',e:'AQAB'}]};
test('trusted issuer only and fixed public URL',async()=>{let calls=0;const fetcher=async(u,o)=>{calls++;assert.equal(u,issuer+'/cdn-cgi/access/certs');assert.equal(o.method,'GET');assert.equal(o.redirect,'error');return Response.json(sample);};assert.deepEqual(await loadAccessJwks(issuer,fetcher),sample);for(const bad of ['http://mock.cloudflareaccess.com','https://mock.cloudflareaccess.com.evil.test','https://mock.cloudflareaccess.com/path','https://evil.test'])assert.equal(await loadAccessJwks(bad,fetcher),null);assert.equal(calls,1);});
test('reject errors, malformed and oversized payloads, private keys',async()=>{for(const make of [()=>new Response('',{status:503}),()=>new Response('bad json'),()=>new Response('x'.repeat(65537)),()=>Response.json({keys:[]}),()=>Response.json({keys:[{...sample.keys[0],d:'private'}]}),()=>Response.json({keys:Array(17).fill(sample.keys[0])})])assert.equal(await loadAccessJwks(issuer,async()=>make()),null);assert.equal(await loadAccessJwks(issuer,async()=>{throw Error('network')}),null);});
