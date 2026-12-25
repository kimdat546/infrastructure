// Node 24. Dashboard Access lifetime and fresh authentication. Offline signed fixtures only.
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

// Keep the expected boundary independent of the implementation.
const month=2_628_000; // Dashboard Access session_duration verified as 730h on 2026-12-20
test('Dashboard read lifetime and sensitive-action freshness are separate limits',()=>{
  assert.equal(MAX_ACCESS_LIFETIME_SECONDS,month);
  assert.equal(FRESH_AUTH_MAX_AGE_SECONDS,300);
});

test('read sessions include the old week boundary and end at exactly 730h',async()=>{
  for(const lifetime of [900,604_800,604_801,month-1,month]){
    assert.equal(await status(issue({exp:sec+lifetime})),200);
  }
  assert.equal(await status(issue({exp:sec+month+1})),401);
});

test('the cap applies to exp minus iat, even with only one second remaining',async()=>{
  const exp=sec+1,iat=exp-month;
  assert.equal(await status(issue({iat,nbf:iat,exp})),200);
  assert.equal(await status(issue({iat:iat-1,nbf:iat-1,exp})),401);
  assert.equal(await status(issue({iat:sec-month,nbf:sec-month,exp:sec})),401);
});

test('a longer session still requires a signed, current, owner-bound application assertion',async()=>{
  const valid={exp:sec+month};
  for(const change of [
    {email:'other-'+env.OWNER},{aud:['b'.repeat(64)]},{aud:[env.AUDIENCE,'other']},
    {iss:'https://other.cloudflareaccess.com'},{type:'org'},{common_name:'svc'},
    {sub:''},{sub:undefined},{iat:sec+1},{nbf:sec+1},{exp:sec},{exp:sec-1},
    {iat:undefined},{nbf:undefined},{exp:undefined}
  ]){
    assert.equal(await status(issue({...valid,...change})),401);
  }
  assert.equal(await status(tamper(issue(valid))),401);
});

test('requireFreshAuth accepts iat now-299 and now-300, rejects now-301 with a re-login reason',async()=>{
  const grant=(iat:number)=>({owner:env.OWNER,issuedAtUnix:iat,expiresAtUnix:iat+month});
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

test('only signed owner GETs receive fixed canonical or legacy page redirects; machines API bytes unchanged',async()=>{
  const clock=mock.method(Date,'now',()=>now);
  const fetch=mock.method(globalThis,'fetch',async()=>Response.json({keys:[jwk]}));
  const machineBytes='{"fixture":"machines", "count":3}\n';
  let calls=0;
  try {
    const worker=createDashboardWorker({
      assets:{'/':['text/html','overview fixture'], '/machines/mac/':['text/html','Mac fixture']},
      async readApi(){throw Error('unexpected provider read');},
      async supplemental(path){
        assert.equal(path,'/api/v1/machines');calls++;
        return new Response(machineBytes,{headers:{...common,'content-type':'application/json'}});
      }
    });
    const request=(path:string,token:string|null=issue(),method='GET')=>worker.fetch(new Request(url+path,
      {method,headers:{host:new URL(url).host,...(token?{'cf-access-jwt-assertion':token}:{})}}),env);
    const targets: [string,string][]=[];
    for(const name of ['machines','finops','activity','resources','compute','projects','network','policies'])
      targets.push(['/'+name,'/'],['/'+name+'/','/']);
    for(const name of ['mac','thinkpad-e480','vps']) targets.push(['/machines/'+name,'/machines/'+name+'/']);
    for(const [path,target] of targets) {
      const allowed=await request(path);
      assert.equal(allowed.status,308,path);
      assert.equal(allowed.headers.get('location'),target);
      for(const [key,value] of Object.entries(common)) assert.equal(allowed.headers.get(key),value);
      assert.equal(await allowed.text(),'');
      const denied=await request(path,null);
      assert.equal(denied.status,401);
      assert.equal(denied.headers.get('location'),null);
      const expired=await request(path,issue({iat:sec-100,nbf:sec-100,exp:sec}));
      assert.equal(expired.status,401);
      assert.equal(expired.headers.get('location'),null);
    }
    assert.equal((await request('/finops?next=https://other.example')).status,400);
    assert.equal((await request('/finops',issue(),'POST')).status,405);
    for(const path of ['/machines/other','/machines/other/','/finops/extra','/api/v1/machines/','/finops%2F']) {
      const r=await request(path);
      assert.equal(r.status,404);
      assert.equal(r.headers.get('location'),null);
    }
    assert.equal(await (await request('/machines/mac/')).text(),'Mac fixture');
    const api=await request('/api/v1/machines');
    assert.equal(api.status,200);
    assert.equal(await api.text(),machineBytes);
    assert.equal(calls,1);
  } finally {fetch.mock.restore();clock.mock.restore();}
});
