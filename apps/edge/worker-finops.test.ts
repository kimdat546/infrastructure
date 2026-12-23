// Node 24. Exercises the Worker request handler with locally signed Access
// claims; only the inventory response and public cert fetch are in-process stubs.
import assert from 'node:assert/strict';
import {generateKeyPairSync,sign} from 'node:crypto';
import {registerHooks} from 'node:module';
import {mock,test} from 'node:test';
import {privateView} from '../dashboard/src/lib/github-billing.ts';

// Rolldown and TypeScript resolve the Worker import without an extension.
// Node's built-in test runner needs an explicit .ts resolution for that import.
const hooks=registerHooks({
  resolve(specifier,context,next) {
    if (context.parentURL?.endsWith('/github-monthly.ts')||context.parentURL?.endsWith('/hourly-evidence.ts'))
      return next(specifier+'.ts',context);
    if (context.parentURL?.endsWith('/apps/edge/worker-http.ts') &&
        ['../dashboard/src/lib/github-billing','../dashboard/src/lib/private-api'].includes(specifier))
      return next(specifier+'.ts',context);
    return next(specifier,context);
  }
});
const {common,createDashboardWorker,deny}=await import('./worker-http.ts');
const {decode}=await import('../dashboard/src/lib/private-api.ts');
const {monthlyRead,monthlyKey}=await import('./github-monthly.ts');
const {GITHUB_OWNER}=await import('./live.ts');
hooks.deregister();

const env={ISSUER:'https://fixture.cloudflareaccess.com',AUDIENCE:'a'.repeat(64),OWNER:'owner@example.test'};
const url='https://infra.hypercoding.dev';
const route='/api/v1/dashboard';
const accept='application/vnd.infra.inventory.v6+json';
const negotiated={accept,'x-infra-view':'finops-v1'};
const now=Date.parse('2024-04-16T10:31:00.000Z');
const sec=now/1000;
const {publicKey,privateKey}=generateKeyPairSync('rsa',{modulusLength:2048});
const jwk={...publicKey.export({format:'jwk'}),kid:'fixture',alg:'RS256',use:'sig'};
const b64=(value:unknown)=>Buffer.from(JSON.stringify(value)).toString('base64url');
function issue(overrides:Record<string,unknown>={}) {
  const head=b64({alg:'RS256',kid:'fixture',typ:'JWT'});
  const payload=b64({iss:env.ISSUER,aud:[env.AUDIENCE],email:env.OWNER,type:'app',sub:'fixture-member',
    iat:sec,nbf:sec,exp:sec+750,...overrides});
  const signed=head+'.'+payload;
  return signed+'.'+sign('RSA-SHA256',Buffer.from(signed),privateKey).toString('base64url');
}
const midnight=sec-sec%86_400;
const inventory={
  schema_version:6,source:'provider_inventory',observed_unix:sec,stale:false,
  counts:{workers:1,pages:0,d1:null,r2:1,zones:1,access:1,tunnels:0},
  github:{public:1,private:1,archived:0,total:2},
  vercel:{projects:1,ready:1,failed:0,missing:0,other:0},
  billing:{subscriptions:null,usage:'denied',credits:'unknown',costs:'not_found'},
  policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false},
  traffic:{start:midnight,end:sec,account:{requests:28,errors:1,subrequests:0},
    dashboard:{requests:9,errors:0,subrequests:0}},
  days:Array.from({length:30},(_,i)=>[midnight-(30-i)*86_400,i,0,0]),
  reference:{basis:'owner_reported_workers_free',daily_requests:100000,reset_unix:midnight+86_400,
    window_closed:false,threshold_pct:null,verified_remaining:null}
};
const dto={
  schema_version:1,source:'github_usage_summary',scope:'personal_account',amounts_reconcile:true,
  account:'fixture-user',period:'2024-04',collected_at:'2024-04-16T10:20:30.000Z',currency:null,
  gross_amount:.320000000375,discount_amount:.320000000125,net_amount:.00000000025,
  groups:[
    {product:'Actions',sku:'test-runner',unit_type:'minutes',quantity:8,
      gross_amount:.32,discount_amount:.32,net_amount:0},
    {product:'Actions',sku:'test-storage',unit_type:'gigabyte-hours',quantity:1.125,
      gross_amount:.000000000375,discount_amount:.000000000125,net_amount:.00000000025}
  ]
};
const binding={owner:env.OWNER,expectedAccount:'fixture-user',expectedPeriod:'2024-04',projection:dto};
type Binding = Omit<typeof binding,'projection'> & {projection:unknown};
function harness(value:Binding|null|false=binding,read=()=>Response.json(inventory,{headers:common}),
    extra=()=>Response.json(null,{headers:common})) {
  let at=now,inventoryReads=0,billingReads=0,certReads=0;
  const restoreClock=mock.method(Date,'now',()=>at);
  const restoreFetch=mock.method(globalThis,'fetch',async(input:RequestInfo|URL,init?:RequestInit)=>{
    assert.equal(input,env.ISSUER+'/cdn-cgi/access/certs');
    assert.equal(new Headers(init?.headers).has('cf-access-jwt-assertion'),false);
    certReads++;
    return Response.json({keys:[jwk]});
  });
  const worker=createDashboardWorker({
    assets:{'/finops/':['text/html','test content only']},
    async readApi() {inventoryReads++;return read();},
    async supplemental() {return extra();},
    ...(value===false?{}:{readSyntheticBilling:()=>{billingReads++;return value;}})
  });
  const send=(path=route,token=issue(),headers:Record<string,string>=negotiated,method='GET')=>worker.fetch(
    new Request(url+path,{method,headers:{host:new URL(url).host,
      ...(token?{'cf-access-jwt-assertion':token}:{}),...headers}}),env);
  return {
    send,advance:(ms:number)=>{at+=ms;},
    reads:()=>({inventoryReads,billingReads,certReads}),
    restore:()=>{restoreFetch.mock.restore();restoreClock.mock.restore();}
  };
}

test('signed owner receives only the negotiated read-only summary and original v6 inventory',async()=>{
  const h=harness();
  try {
    const response=await h.send();
    assert.equal(response.status,200);
    assert.equal(response.headers.get('cache-control'),'private, no-store');
    assert.equal(response.headers.get('vary'),'Accept, X-Infra-View');
    const seen=await response.clone().json();
    assert.deepEqual(seen,{inventory,github_billing_view:{
      expected_account:'fixture-user',expected_period:'2024-04',
      expires_at_unix:sec+750,verified_monthly_summary:dto
    }});
    const consumed=await privateView(true,new AbortController().signal,decode,async()=>response,()=>now);
    assert.deepEqual(consumed.snapshot,inventory);
    assert.equal(consumed.billing.state,'ready');
    if (consumed.billing.state==='ready') {
      assert.equal(consumed.billing.summary.groups[0].net_amount,0);
      assert.equal(consumed.billing.summary.groups[1].net_amount,.00000000025);
      assert.equal(consumed.billing.summary.groups[1].unit_type,'gigabyte-hours');
      assert.equal(consumed.billing.expiresAt,(sec+750)*1000);
    }
    assert.equal(h.reads().billingReads,1);
  } finally {h.restore();}
});

test('both week and 730h Access sessions cap the billing view lease at 15 minutes',async()=>{
  const h=harness();
  try {
    for(const lifetime of [604_800,2_628_000]){
      const response=await h.send(route,issue({exp:sec+lifetime}));
      assert.equal(response.status,200);
      assert.equal((await response.clone().json()).github_billing_view.expires_at_unix,sec+900);
      const consumed=await privateView(true,new AbortController().signal,decode,async()=>response,()=>now);
      assert.equal(consumed.billing.state,'ready');
    }
  } finally {h.restore();}
});

test('a long read grant is not reused after Access stops supplying an assertion',async()=>{
  const h=harness(false);
  try {
    const grant=issue({exp:sec+2_628_000});
    assert.equal((await h.send(route,grant)).status,200);
    const denied=await h.send(route,'');
    assert.equal(denied.status,401);
    assert.equal(denied.headers.get('cache-control'),'private, no-store');
    assert.deepEqual(await denied.json(),{error:'request_denied'});
    assert.equal((await h.send(route,grant,negotiated,'POST')).status,405);
    assert.equal(h.reads().inventoryReads,1);
    assert.equal(h.reads().billingReads,0);
  } finally {h.restore();}
});

test('anonymous, invalid, wrong-owner and expired Access do not reach either read',async()=>{
  const h=harness();
  try {
    for(const token of ['', 'invalid', issue({email:'other@example.test'}),
      issue({exp:sec}),issue({aud:['b'.repeat(64)]})]){
      const r=await h.send(route,token);
      assert.equal(r.status,401);
      assert.equal(r.headers.get('cache-control'),'private, no-store');
      assert.deepEqual(await r.json(),{error:'request_denied'});
    }
    const counts=h.reads();
    assert.equal(counts.inventoryReads,0);
    assert.equal(counts.billingReads,0);
  } finally {h.restore();}
});

test('strict same-origin, GET and query-free routing hold before optional billing is read',async()=>{
  const h=harness();
  try {
    for(const [r,status] of [
      [await h.send(route,issue(),{...negotiated,origin:'https://other.example.test'}),403],
      [await h.send(route,issue(),negotiated,'POST'),405],
      [await h.send(route+'?month=2024-04'),400],
      [await h.send('/api/v1/finops'),404]
    ] as const){
      assert.equal(r.status,status);
      assert.equal(r.headers.get('cache-control'),'private, no-store');
      assert.deepEqual(await r.json(),{error:'request_denied'});
    }
    assert.equal(h.reads().billingReads,0);
    assert.equal(h.reads().inventoryReads,0);
  } finally {h.restore();}
});

test('missing injection or exact opt-in serves plain compatible inventory without any fallback',async()=>{
  const normal=harness(false);
  try {
    const response=await normal.send();
    assert.equal(await response.text(),JSON.stringify(inventory));
    assert.equal(normal.reads().billingReads,0);
  } finally {normal.restore();}

  const h=harness();
  try {
    const unnegotiated:Record<string,string>[]=[{accept},{accept,'x-infra-view':'finops-v2'},
      {accept:'application/vnd.infra.inventory.v5+json','x-infra-view':'finops-v1'}];
    for(const header of unnegotiated){
      assert.equal(await (await h.send(route,issue(),header)).text(),JSON.stringify(inventory));
    }
    assert.equal(await (await h.send('/finops/')).text(),'test content only');
    assert.equal(h.reads().billingReads,0);
  } finally {h.restore();}
});

test('unavailable or wrong binding, account, period, source, dates or totals emit no billing fields',async()=>{
  const inputs: Array<Binding|null> = [
    null,{...binding,owner:'other@example.test'},{...binding,expectedAccount:'other-user'},
    {...binding,expectedPeriod:'2024-03'},{...binding,projection:null},
    ...[
      {account:'other-user'},{period:'2024-03'},{source:'github_usage_detail'},
      {collected_at:'2024-04-20T00:00:00.000Z'},{groups:[]},{net_amount:0},
      {groups:[{...dto.groups[0],repositoryName:'not-in-view'},dto.groups[1]]}
    ].map(delta=>({...binding,projection:{...dto,...delta}}))
  ];
  for(const input of inputs){
    const h=harness(input);
    try {
      const response=await h.send();
      assert.equal(response.status,200);
      assert.equal(response.headers.get('cache-control'),'private, no-store');
      assert.equal(await response.text(),JSON.stringify(inventory));
    } finally {h.restore();}
  }
});

test('an expired lease during asynchronous inventory and a denied inventory never leak billing',async()=>{
  const h=harness(binding,()=>{
    h.advance(1_000);
    return Response.json(inventory,{headers:common});
  });
  try {
    const r=await h.send(route,issue({exp:sec+1}));
    assert.equal(r.status,401);
    assert.deepEqual(await r.json(),{error:'request_denied'});
    assert.equal(h.reads().billingReads,0);
  } finally {h.restore();}

  const unavailable=harness(binding,()=>deny(503));
  try {
    const r=await unavailable.send();
    assert.equal(r.status,503);
    assert.deepEqual(await r.json(),{error:'request_denied'});
    assert.equal(unavailable.reads().billingReads,0);
  } finally {unavailable.restore();}
});


test('each private API withholds its response when a 730h session expires mid-read',async()=>{
  const exp=sec+1,iat=exp-2_628_000;
  for(const path of ['/api/v1/session','/api/v1/dashboard','/api/v1/audit','/api/v1/machines',
    '/api/v1/machine-history','/api/v1/activity','/api/v1/storage']) {
    let reads=0;
    const read=()=>{
      reads++;
      h.advance(1_000);
      return Response.json({test_only:true},{headers:common});
    };
    const h=harness(false,read,read);
    try {
      const r=await h.send(path,issue({iat,nbf:iat,exp}),{accept});
      assert.equal(reads,1,'valid until the read completes');
      assert.equal(r.status,401);
      assert.equal(r.headers.get('cache-control'),'private, no-store');
      assert.deepEqual(await r.json(),{error:'request_denied'});
    } finally {h.restore();}
  }
});

test('the optional view rejects non-v6, non-JSON or oversized inventory before emitting a DTO',async()=>{
  for(const read of [
    ()=>Response.json({schema_version:5},{headers:common}),
    ()=>Response.json({...inventory,policy:{...inventory.policy,new_jobs_allowed:true}},{headers:common}),
    ()=>new Response('<html>not an inventory</html>',{headers:common}),
    ()=>Response.json({...inventory,padding:'x'.repeat(32_769)},{headers:common})
  ]){
    const h=harness(binding,read);
    try {
      const r=await h.send();
      assert.equal(r.status,503);
      assert.equal(r.headers.get('cache-control'),'private, no-store');
      assert.deepEqual(await r.json(),{error:'request_denied'});
    } finally {h.restore();}
  }
});

test('monthly GET caches only a checked view or fixed failure; no retry, stale fallback or cross-month evidence',async()=>{
  const stored=new Map<string,string>(), cache={
    async match(key:string){const s=stored.get(key);return s?new Response(s):undefined;},
    async put(key:string,r:Response){stored.set(key,await r.text());}};
  const secret='unused-fixture-credential',marker='private-fixture-name', calls:string[]=[];
  const source={GH_READ_TOKEN:secret};
  let at=Date.parse('2024-04-30T23:30:00.000Z'), status=200, raw='{"fixture":"'+marker+'"}';
  const projected={...dto,account:GITHUB_OWNER,period:'2024-04',collected_at:new Date(at).toISOString(),
    gross_amount:2,discount_amount:2,net_amount:0,
    groups:[{product:'Actions',sku:'test',unit_type:'minutes',quantity:1,gross_amount:2,discount_amount:2,net_amount:0}]};
  let projects=0;
  const project=(bytes:Uint8Array,account:string,token:string,ts:string)=>{
    projects++;assert.equal(account,GITHUB_OWNER);assert.equal(token,secret);
    assert.equal(ts,new Date(at).toISOString());return new TextDecoder().decode(bytes)===raw?projected:null;
  };
  const get=async(url:string,init:RequestInit)=>{
    calls.push(url);
    assert.equal(init.method,'GET');assert.equal(init.redirect,'manual');assert.equal(init.cache,'no-store');
    assert.equal(new Headers(init.headers).get('authorization'),'Bearer '+secret);
    return new Response(raw,{status});
  };
  const read=()=>monthlyRead(source,cache,project,get,()=>at);
  assert.deepEqual(await read(),{summary:projected});
  assert.deepEqual(await read(),{summary:projected});
  assert.deepEqual(calls,['https://api.github.com/users/'+GITHUB_OWNER+'/settings/billing/usage/summary?year=2024&month=4']);
  assert.equal(projects,1);
  for(const text of stored.values())for(const forbidden of [marker,secret,raw])assert(!text.includes(forbidden));
  at=Date.parse('2024-05-01T00:01:00.000Z');status=403;
  assert.deepEqual(await read(),{reason:'denied'});
  assert.deepEqual(await read(),{reason:'denied'});
  assert.equal(projects,1);assert.equal(calls.length,2);assert.match(calls[1],/year=2024&month=5$/);
  // An old month's valid projection is not evidence for the new month.
  at+=3_600_000;status=200;
  assert.deepEqual(await read(),{reason:'invalid_summary'});
  assert.equal(projects,2);
  stored.delete(monthlyKey('2024-05'));
  assert.deepEqual(await monthlyRead(source,cache,()=>null,get,()=>at),{reason:'invalid_summary'});
  stored.clear();status=401;
  assert.deepEqual(await read(),{reason:'denied'});assert.deepEqual(await read(),{reason:'denied'});
  assert.equal(calls.length,5);
  stored.clear();
  assert.deepEqual(await monthlyRead(source,cache,project,async()=>new Response('x'.repeat(1_048_577)),()=>at),
    {reason:'invalid_summary'});
  assert.equal(projects,2);
});

test('monthly provider deadline returns fixed Unknown, never a provider error or another request',async()=>{
  let calls=0;
  const source={GH_READ_TOKEN:'synthetic'};
  let lifetime:string|null=null;
  const cache={async match(){return undefined;},async put(_key:string,r:Response){lifetime=r.headers.get('cache-control');}};
  const res=await monthlyRead(source,cache,()=>assert.fail('no projection'),async(_,init)=>{
    calls++;
    return new Promise<Response>((_,reject)=>init.signal!.addEventListener('abort',()=>reject(Error('private-marker')),{once:true}));
  },()=>now);
  assert.deepEqual(res,{reason:'timeout'});
  assert.equal(lifetime,'max-age=300');
  assert.equal(calls,1);
});

test('transient monthly failures expire at 300s; parallel callers share one refresh; denial stays hourly',async()=>{
  const stored=new Map<string,string>(), ttls:string[]=[];
  const cache={async match(k:string){return stored.has(k)?new Response(stored.get(k)):undefined;},
    async put(k:string,r:Response){stored.set(k,await r.text());ttls.push(r.headers.get('cache-control')!);}};
  const env={GH_READ_TOKEN:'fixture-token'}, base=Date.parse('2024-04-01T01:00:00.000Z');
  let at=base,status=200,calls=0;
  const get=async()=>{calls++;return new Response('{}',{status});};
  const read=()=>monthlyRead(env,cache,()=>null,get,()=>at);
  assert.match(monthlyKey('2024-04'),/\/v2\/2024-04$/);
  // The fake cache intentionally ignores HTTP TTL, so application expiry is independently tested.
  for(const [code,http] of [['invalid_summary',200],['provider_unavailable',503],['denied',403]] as const){
    stored.clear();calls=0;at=base;status=http;const ttl=code==='denied'?3600:300;
    assert.deepEqual(await read(),{reason:code});
    assert.equal(ttls.at(-1),'max-age='+ttl);
    at+=(ttl-1)*1000;await Promise.all([read(),read()]);assert.equal(calls,1);
    at+=1000;
    const fresh=await Promise.all([read(),read(),read()]);
    assert(fresh.every(v=>'reason' in v && v.reason===code));
    assert.equal(calls,2);
  }
});

test('signed finops-v1 preserves the reported mismatch and its explicit flag',async()=>{
  const money={gross_amount:7.902,discount_amount:7.974,net_amount:0};
  const summary={...dto,...money,amounts_reconcile:false,
    groups:[{product:'Actions',sku:'actions_linux',unit_type:'minutes',quantity:1317,...money}]};
  const h=harness({...binding,projection:summary});
  try{
    const response=await h.send();
    assert.equal(response.status,200);
    const got=await privateView(true,new AbortController().signal,decode,async()=>response,()=>now);
    assert.equal(got.billing.state,'ready');
    if(got.billing.state==='ready')assert.deepEqual(got.billing.summary,summary);
  }finally{h.restore();}
});
