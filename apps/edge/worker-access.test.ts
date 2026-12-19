// Node 24. Access session lifetime (owner decision 2026-12-19: up to 7 days) and
// the requireFreshAuth step-up helper. Locally signed claims; no network.
import assert from 'node:assert/strict';
import {generateKeyPairSync,sign} from 'node:crypto';
import {registerHooks} from 'node:module';
import {mock,test} from 'node:test';

const hooks=registerHooks({
  resolve(specifier,context,next) {
    if (context.parentURL?.endsWith('/apps/edge/worker-http.ts') &&
        ['../dashboard/src/lib/github-billing','../dashboard/src/lib/private-api'].includes(specifier))
      return next(specifier+'.ts',context);
    return next(specifier,context);
  }
});
const {FRESH_AUTH_MAX_AGE_SECONDS,MAX_ACCESS_LIFETIME_SECONDS,common,createDashboardWorker,requireFreshAuth}=
  await import('./worker-http.ts');
hooks.deregister();

const env={ISSUER:'https://fixture.cloudflareaccess.com',AUDIENCE:'a'.repeat(64),OWNER:'owner@example.test'};
const url='https://infra.hypercoding.dev';
const now=Date.parse('2026-12-19T03:00:00.000Z');
const sec=now/1000;
const {publicKey,privateKey}=generateKeyPairSync('rsa',{modulusLength:2048});
const jwk={...publicKey.export({format:'jwk'}),kid:'fixture',alg:'RS256',use:'sig'};
const b64=(value:unknown)=>Buffer.from(JSON.stringify(value)).toString('base64url');
function issue(overrides:Record<string,unknown>={}) {
  const signed=b64({alg:'RS256',kid:'fixture',typ:'JWT'})+'.'+b64({iss:env.ISSUER,aud:[env.AUDIENCE],
    email:env.OWNER,type:'app',sub:'fixture-member',iat:sec,nbf:sec,exp:sec+750,...overrides});
  return signed+'.'+sign('RSA-SHA256',Buffer.from(signed),privateKey).toString('base64url');
}

const tamper=(t:string)=>t.slice(0,-2)+(t.endsWith('AA')?'BA':'AA');

async function status(token:string) {
  const clock=mock.method(Date,'now',()=>now);
  const fetch=mock.method(globalThis,'fetch',async()=>Response.json({keys:[jwk]}));
  try {
    const worker=createDashboardWorker({
      assets:{},
      async readApi() {return Response.json({read_only:true},{headers:common});},
      async supplemental() {return Response.json(null,{headers:common});}
    });
    const r=await worker.fetch(new Request(url+'/api/v1/session',
      {headers:{host:new URL(url).host,'cf-access-jwt-assertion':token}}),env);
    return r.status;
  } finally {fetch.mock.restore();clock.mock.restore();}
}

test('named limits: 7-day dashboard session, 5-minute step-up',()=>{
  assert.equal(MAX_ACCESS_LIFETIME_SECONDS,7*24*60*60);
  assert.equal(FRESH_AUTH_MAX_AGE_SECONDS,5*60);
});

test('an Access assertion living exactly 7 days is accepted; 7 days + 1 s is rejected',async()=>{
  assert.equal(await status(issue({exp:sec+604_800})),200);
  assert.equal(await status(issue({exp:sec+604_801})),401);
  // A session signed in days ago keeps working until its own exp.
  assert.equal(await status(issue({iat:sec-3*86_400,nbf:sec-3*86_400,exp:sec+4*86_400})),200);
  assert.equal(await status(issue({iat:sec-3*86_400,nbf:sec-3*86_400,exp:sec+4*86_400+1})),401);
});

test('other assertion checks are unchanged by the longer lifetime',async()=>{
  const week=sec+604_800;
  for (const bad of [issue({exp:week,email:'other@example.test'}),issue({exp:week,aud:['b'.repeat(64)]}),
    issue({exp:week,iss:'https://other.cloudflareaccess.com'}),issue({exp:week,type:'org'}),
    issue({exp:week,iat:sec+1}),issue({exp:week,nbf:sec+1}),issue({exp:sec}),issue({iat:sec-800,nbf:sec-800,exp:sec}),
    issue({exp:week,common_name:'svc'}),tamper(issue({exp:week}))]) {
    assert.equal(await status(bad),401);
  }
});

test('requireFreshAuth accepts iat now-299 and now-300, rejects now-301 with a re-login reason',async()=>{
  const grant=(iat:number)=>({owner:env.OWNER,issuedAtUnix:iat,expiresAtUnix:sec+604_800});
  assert.equal(requireFreshAuth(grant(sec-299),now),null);
  assert.equal(requireFreshAuth(grant(sec-300),now),null);
  assert.equal(requireFreshAuth(grant(sec),now),null);
  for (const iat of [sec-301,sec-86_400,sec+1,Number.NaN]) {
    const r=requireFreshAuth(grant(iat),now);
    assert(r);
    assert.equal(r.status,401);
    assert.equal(r.headers.get('cache-control'),'private, no-store');
    assert.equal(r.headers.get('content-type'),'application/json');
    assert.deepEqual(await r.json(),
      {error:'reauth_required',reason:'access_login_older_than_max_age',max_age_seconds:300});
  }
});

test('requireFreshAuth defaults to the current clock',()=>{
  const clock=mock.method(Date,'now',()=>now);
  try {
    assert.equal(requireFreshAuth({owner:env.OWNER,issuedAtUnix:sec-299,expiresAtUnix:sec+60}),null);
    assert.equal(requireFreshAuth({owner:env.OWNER,issuedAtUnix:sec-301,expiresAtUnix:sec+60})?.status,401);
  } finally {clock.mock.restore();}
});
