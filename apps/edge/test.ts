// Run with Node 24 and an isolated Miniflare installation. No Cloudflare account required.
import { createRequire } from 'node:module';
import {resolve} from 'node:path';
import {generateKeyPairSync, sign} from 'node:crypto';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {loadMiniflare} from './miniflare-qa.ts';
import {cacheKeys,GITHUB_OWNER} from './live.ts';
const {Miniflare,Response:MfResponse}=loadMiniflare();
const {chromium,expect} = createRequire(resolve('apps/dashboard/package.json'))('@playwright/test');
const root=resolve('target/edge');
const origin='https://infra.hypercoding.dev';
const issuer='https://fixture.cloudflareaccess.com';
const owner='owner@example.test';
const aud='a'.repeat(64);
const now=Math.floor(Date.now()/1000);
const {publicKey,privateKey}=generateKeyPairSync('rsa',{modulusLength:2048});
const jwk={...publicKey.export({format:'jwk'}),kid:'test',alg:'RS256',use:'sig'};
const to64=(x:object)=>Buffer.from(JSON.stringify(x)).toString('base64url');
function issue(overrides={},header={}) {
  const data=to64({alg:'RS256',typ:'JWT',kid:'test',...header})+'.'+to64({iss:issuer,aud:[aud],type:'app',sub:'user',email:owner,iat:now,nbf:now,exp:now+750,...overrides});
  return data+'.'+sign('RSA-SHA256',Buffer.from(data),privateKey).toString('base64url');
}
declare const worker: {fetch(request:Request,env:unknown,ctx:unknown):Promise<Response>};
let calls=0;
let response='oversize';
// Mocked provider APIs (never the network). 'fail' answers 401 to every provider call.
const CF_TOKEN='cf-fixture-'+'s'.repeat(30),GH_TOKEN='gh-fixture-'+'t'.repeat(30);
const account='0123456789abcdef0123456789abcdef';
let providers:'fail'|'ok'='fail';
let billingMode:'denied'|'ok'|'unreconciled'='denied';
let badMonthly:((text:string)=>Response)|undefined;
let storageReady=false;
const providerCalls:{url:string;auth:string|null}[]=[];
function provider(req:Request,body:any):Response {
  const u=new URL(req.url);
  if(u.host==='api.github.com' && u.pathname==='/users/'+GITHUB_OWNER+'/settings/billing/usage/summary'){
    assert.equal(req.method,'GET');
    assert.equal(req.headers.get('authorization'),'Bearer '+GH_TOKEN);
    if(billingMode==='denied')return Response.json({message:'private-marker'},{status:403});
    const year=Number(u.searchParams.get('year')),month=Number(u.searchParams.get('month'));
    const amounts=billingMode==='ok'?{sku:'example-ci',grossQuantity:12,grossAmount:.96,discountAmount:.96}:
      {sku:'actions_linux',grossQuantity:1317,discountQuantity:1329,grossAmount:7.902,discountAmount:7.974};
    const text=JSON.stringify({user:GITHUB_OWNER,timePeriod:{year,month},usageItems:[{product:'Actions',
      unitType:'minutes',...amounts,netAmount:0,repositoryName:'private-marker'}]});
    return badMonthly?badMonthly(text):new Response(text);
  }
  const isStorage=body?.query?.includes('query Storage');
  if(providers==='fail'&&!(storageReady&&(isStorage||u.pathname==='/client/v4/accounts')))
    return Response.json({success:false},{status:401});
  const list=(result:unknown)=>Response.json({success:true,result,result_info:{page:1,total_pages:1}});
  if(u.host==='api.github.com'){
    if(u.pathname==='/user') return Response.json({login:GITHUB_OWNER});
    return Response.json(u.searchParams.get('page')==='1'?[
      {id:1,name:'infrastructure',owner:{login:GITHUB_OWNER},visibility:'public',archived:false},
      {id:2,name:'secret-project',owner:{login:GITHUB_OWNER},visibility:'private',archived:true},
      {id:3,name:'shared',owner:{login:'collaborator-owner'},visibility:'private',archived:false}]:[]);
  }
  const p=u.pathname.replace('/client/v4','').replace('/accounts/'+account,'');
  const t=Math.floor(Date.now()/1000),midnight=t-t%86400;
  if(p==='/accounts') return list([{id:account}]);
  if(p==='/workers/scripts') return list([{id:'infra-dashboard'},{id:'mcp'}]);
  if(p==='/zones') return list([{id:'z',account:{id:account}}]);
  if(p==='/r2/buckets') return Response.json({success:true,result:{buckets:[]}});
  if(['/pages/projects','/access/apps','/cfd_tunnel','/subscriptions'].includes(p)) return list([{id:'x'}]);
  if(p==='/d1/database') return list([{uuid:'d'}]);
  if(p.startsWith('/billing/')) return Response.json({success:false},{status:403});
  if(p==='/graphql' && isStorage){
    const dates=Array.from({length:7},(_,i)=>new Date((midnight-(7-i)*86400)*1000).toISOString().slice(0,10));
    return Response.json({data:{viewer:{accounts:[{accountTag:account,d1:dates.map((date,i)=>({
      dimensions:{date},sum:{rowsRead:100+i,rowsWritten:12}})),r2:dates.map((date,i)=>({dimensions:{date},sum:{requests:i}})).reverse()}]}}});
  }
  if(p==='/graphql' && body.query.includes('query Totals')) return Response.json({data:{viewer:{accounts:[{accountTag:account,
    settings:{workersInvocationsAdaptive:{enabled:true,notOlderThan:10*86400,maxDuration:31*86400}},
    day:[{sum:{requests:77,errors:1,subrequests:5}}],dashboard:[{sum:{requests:7,errors:0,subrequests:1}}]}]}}});
  if(p==='/graphql') return Response.json({data:{viewer:{accounts:[{accountTag:account,days:[
    {dimensions:{date:new Date((midnight-86400)*1000).toISOString().slice(0,10)},sum:{requests:40,errors:2,subrequests:3}}]}]}}});
  return new Response(null,{status:599});
}
// Miniflare forwards the local socket as Host. Restore the simulated edge Host
// in a test-only entrypoint while executing the actual release modules unchanged.
async function ingress(request:Request,env:unknown,ctx:unknown) {
  const r=new Request(request);
  r.headers.set('host',r.headers.get('x-test-host')??new URL(r.url).host);
  r.headers.delete('x-test-host');
  return worker.fetch(r,env,ctx);
}
const mf=new Miniflare({
  host:'127.0.0.1',cf:false,compatibilityDate:'2026-07-30',modulesRoot:root,
  modules:[{type:'ESModule',path:root+'/test.js',contents:"import worker from './worker.js'; export default {fetch:"+ingress.toString()+"};"},
    {type:'ESModule',path:root+'/worker.js'},{type:'ESModule',path:root+'/assets.js'},{type:'CompiledWasm',path:root+'/api.wasm'}],
  d1Databases:['MACHINES'],
  bindings:{ISSUER:issuer,OWNER:owner,AUDIENCE:aud,CF_READ_TOKEN:CF_TOKEN,GH_READ_TOKEN:GH_TOKEN,
    STORAGE:'legacy value deliberately unusable'},
  outboundService:async(req:Request)=>{
    const host=new URL(req.url).host;
    if(host==='api.cloudflare.com' || host==='api.github.com'){
      providerCalls.push({url:req.url,auth:req.headers.get('authorization')});
      assert(!req.headers.has('cf-access-jwt-assertion') && !req.headers.has('cookie'));
      // Slow but valid cold refresh: beyond the former UI timeout, inside the 8s provider limit.
      if(providers==='ok' && host==='api.github.com' && new URL(req.url).pathname==='/user')
        await new Promise(resolve=>setTimeout(resolve,6000));
      return provider(req,req.method==='POST'?await req.json():null);
    }
    calls++;
    assert.equal(req.url,issuer+'/cdn-cgi/access/certs');
    assert(!req.headers.has('cf-access-jwt-assertion') && !req.headers.has('cookie'));
    if(response==='oversize') return new Response('x'.repeat(65537));
    if(response==='redirect') return new Response(null,{status:302,headers:{location:'https://example.invalid'}});
    return Response.json({keys:response==='duplicate'?[jwk,jwk]:[jwk]});
  }
});
const token=issue();
const service=await mf.getWorker();
const send=(path:string,jwt=token,headers={},method='GET')=>service.fetch(origin+path,{method,headers:{host:new URL(origin).host,...(jwt?{'cf-access-jwt-assertion':jwt}:{}),...headers}});
try {
  await mf.ready;
  assert.equal((await send('/','')).status,401);
  assert.equal((await send('/',token,{origin:'https://wrong.test'})).status,403);
  assert.equal((await send('/',token,{'x-test-host':'wrong.test'})).status,403);
  assert.equal(calls,0);
  for(const mode of ['oversize','redirect','duplicate']) {
    response=mode;
    assert.equal((await send('/')).status,503);
  }
  response='ok';
  for (const bad of [issue({email:'wrong@example.test'}),issue({aud:['b'.repeat(64)]}),issue({iss:'https://other.test'}),
    issue({exp:now-1}),issue({nbf:now+120}),issue({exp:now+2_628_001}),issue({type:'org'}),issue({common_name:'service'}),
    issue({},{alg:'none'}),issue({},{kid:'other'}),issue({},{jku:'https://other.test'}),token+','+token,token.slice(0,-2)+(token.endsWith('AA')?'BA':'AA')]) {
    assert.equal((await send('/',bad)).status,401);
  }
  assert.equal((await send('/',token,{},'POST')).status,405);
  assert.equal((await send('/?q=test')).status,400);
  assert.equal((await send('/api/v1/unknown')).status,404);
  const session=await send('/api/v1/session');
  assert.equal(session.status,200);
  assert.equal((await session.json()).read_only,true);
  assert.equal((await send('/api/v1/session',issue({exp:now+604800}))).status,200,'7-day Access session accepted');
  const longRead=issue({exp:now+2_628_000});
  assert.equal((await send('/',longRead)).status,200,'730h Dashboard shell accepted');
  assert.equal((await send('/api/v1/session',longRead)).status,200,'730h session accepted');
  assert.equal((await send('/api/v1/session','')).status,401,'a prior read is never a grant');
  const cache=(await mf.getCaches()).default;
  // Seed the Cache API record the Worker would have stored after a successful refresh.
  const seed=(record:unknown)=>cache.put(cacheKeys.data,new MfResponse(JSON.stringify(record),
    {headers:{'content-type':'application/json','cache-control':'max-age=604800'}}));
  const machines=await mf.getD1Database('MACHINES');
  await machines.prepare(readFileSync('apps/telemetry/schema.sql','utf8')).run();
  assert.equal((await send('/api/v1/machine-history')).status,503,'history endpoint fails closed before the migration');
  for(const name of ['audit','audit-index','history'])await machines.prepare(readFileSync('apps/telemetry/'+name+'.sql','utf8')).run();
  const event={action:'rollback',node:'thinkpad-e480',code:'recovered',trace:'c'.repeat(32),observed:now-5,sent:now,version:2,target:1,elapsed_ms:1550};

  const sample={schema:1,node:'vps',observed:now-60,cpu_bp:4150,memory_bytes:[1073741824,536870912],
    root_bytes:[2147483648,1073741824],network_bps:[1024,128],uptime_s:7200};
  await machines.prepare('INSERT INTO machine_status VALUES(?,?,?)').bind('vps',sample.observed,JSON.stringify(sample)).run();
  await machines.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)').bind(event.node,event.trace,now,JSON.stringify(event)).run();
  assert.deepEqual(await (await send('/api/v1/audit')).json(),[event]);
  assert.deepEqual(await (await send('/api/v1/machine-history')).json(),[]);
  const hour=now-now%3600;
  const put=(node:string,t:number,cpu:number,mem:number|null)=>machines.prepare(
    'INSERT INTO machine_metrics(node,observed,cpu_bp,memory_total,memory_available,root_total,root_available,rx_bps,tx_bps,uptime_s) VALUES(?,?,?,?,?,?,?,?,?,?)')
    .bind(node,t,cpu,mem===null?null:1000,mem===null?null:1000-mem,200,50,10,4,60).run();
  await put('vps',hour-8*86400,9000,1);
  await put('vps',hour-3600,1000,100);await put('vps',hour-3600+300,2001,201);
  await put('vps',hour,500,null);await put('thinkpad-e480',hour-7200,100,10);
  // Schema 2 overload columns: averages for sustained load, worst-of-hour for levels and temperature.
  const over=(t:number,v:number[])=>machines.prepare('UPDATE machine_metrics SET load1_x100=?,swap_used=?,swap_total=?,psi_cpu_bp=?,'+
    'psi_memory_bp=?,psi_memory_full_bp=?,psi_io_bp=?,temp_dc=?,mem_pressure=?,thermal=?,cpu_limit_pct=? WHERE node=? AND observed=?')
    .bind(...v,'vps',t).run();
  await over(hour-3600,[300,100,1000,1000,2000,100,10,600,0,0,100]);
  await over(hour-3600+300,[501,201,1000,2001,4001,301,30,-50,2,3,70]);
  const none={load1_x100:null,swap_used:null,swap_total:null,psi_cpu_bp:null,psi_memory_bp:null,psi_memory_full_bp:null,
    psi_io_bp:null,temp_dc_max:null,mem_pressure_max:null,thermal_max:null,cpu_limit_min:null};
  assert.deepEqual(await (await send('/api/v1/machine-history',longRead)).json(),[
    {node:'thinkpad-e480',hour:hour-7200,samples:1,cpu_bp:100,memory_used:10,memory_total:1000,root_used:150,root_total:200,rx_bps:10,tx_bps:4,...none},
    {node:'vps',hour:hour-3600,samples:2,cpu_bp:1501,memory_used:151,memory_total:1000,root_used:150,root_total:200,rx_bps:10,tx_bps:4,
      load1_x100:401,swap_used:151,swap_total:1000,psi_cpu_bp:1501,psi_memory_bp:3001,psi_memory_full_bp:201,psi_io_bp:20,
      temp_dc_max:600,mem_pressure_max:2,thermal_max:3,cpu_limit_min:70},
    {node:'vps',hour,samples:1,cpu_bp:500,memory_used:null,memory_total:null,root_used:150,root_total:200,rx_bps:10,tx_bps:4,...none}]);
  for(const item of ['audit','activity','storage','machines','machine-history','services']){
    const path='/api/v1/'+item;
    assert.equal((await send(path,'')).status,401);
    assert.equal((await send(path,issue({email:'wrong@example.test'}))).status,401);
    assert.equal((await send(path,token,{},'POST')).status,405);
    assert.equal((await send(path+'?a=1')).status,400);
  }
  assert.deepEqual(await (await send('/api/v1/machines')).json(),[sample]);
  // Schema 2 rows are exposed with their overload fields; schema 1 rows stay as stored (clients treat absent as null).
  const mac={schema:2,node:'mac',observed:now-30,cpu_bp:1614,memory_bytes:[25769803776,7953252352],root_bytes:[245107195904,42285334528],
    network_bps:[19738,20265],uptime_s:52766,load_x100:[316,355,359],swap_bytes:[0,0],psi_bp:null,temp_dc:null,
    mem_pressure:'warn',thermal:'serious',cpu_limit_pct:null};
  await machines.prepare('INSERT INTO machine_status VALUES(?,?,?)').bind('mac',mac.observed,JSON.stringify(mac)).run();
  assert.deepEqual(await (await send('/api/v1/machines',longRead)).json(),[mac,sample]);
  await machines.prepare('UPDATE machine_status SET payload=? WHERE node=?').bind(JSON.stringify({...mac,thermal:'hot'}),'mac').run();
  assert.equal((await send('/api/v1/machines')).status,503,'malformed stored schema 2 fails closed');
  await machines.prepare("DELETE FROM machine_status WHERE node='mac'").run();
  await machines.prepare('UPDATE machine_status SET payload=?').bind(JSON.stringify({...sample,private:'refused'})).run();
  assert.equal((await send('/api/v1/machines')).status,503);
  await machines.prepare('UPDATE machine_status SET payload=?').bind(JSON.stringify(sample)).run();
  assert.deepEqual(await (await send('/api/v1/storage')).json(),{status:'unknown',reason:'denied'});
  const five={accept:'application/vnd.infra.inventory.v5+json'};
  assert.equal((await send('/api/v1/dashboard','',five)).status,401);
  // Nothing cached and every provider call denied: fail closed, no partial data.
  assert.equal((await send('/api/v1/dashboard',token,five)).status,503);
  assert.equal((await send('/api/v1/activity')).status,503);
  assert(providerCalls.length>0 && providerCalls.length<=31);
  // With each provider denied, the signed read still returns the exact services DTO.
  const sr=await send('/api/v1/services',longRead),sv=await sr.json();
  assert.equal(sr.status,200);assert.equal(sr.headers.get('cache-control'),'private, no-store');
  assert(Number.isSafeInteger(sv.observed_unix)&&sv.observed_unix>=now-60&&sv.observed_unix<=Math.floor(Date.now()/1000));
  assert.deepEqual(sv,{observed_unix:sv.observed_unix,actions:{private_minutes:null,compute_used_usd:null,compute_included_usd:null},
    ci:{state:null,finished_unix:null},backup:{last_success_unix:null},
    expiries:[{id:'hosting',date:'2027-08-18'},{id:'vps',date:'2027-11-29'}]});
  const inventory=[Math.floor(now/86400)*86400-129600,11,2,-1,3,4,5,0,9,4,2,5,3,1,0,7,0,0,0,1234,3,456,22,0,2];
  const midnight=inventory[0]-inventory[0]%86400;
  const days=Array.from({length:30},(_,i)=>[midnight-(30-i)*86400,100+i,0,i]);
  // An old cached record keeps being served while providers keep failing (stale flag from Rust).
  await seed({inventory,days});
  assert.deepEqual(await (await send('/api/v1/activity')).json(),[[inventory[0],1234,3]]);
  const daily=await send('/api/v1/dashboard',token,five);
  assert.equal(daily.status,200);
  assert.match(daily.headers.get('cache-control'),/no-store/);
  const report=await daily.json();
  assert.equal(report.schema_version,5);
  assert.deepEqual(report.days,days);
  assert.equal(report.policy.new_jobs_allowed,false);
  assert.equal('reference' in report,false);
  const six={accept:'application/vnd.infra.inventory.v6+json'};
  assert.equal((await send('/api/v1/dashboard','',six)).status,401);
  const compare=await (await send('/api/v1/dashboard',longRead,six)).json();
  assert.equal(compare.schema_version,6);
  // Only the exact owner negotiation can read monthly usage. A provider denial does not hide inventory.
  const absent=await send('/api/v1/dashboard',token,{...six,'x-infra-view':'finops-v1'});
  assert.equal(absent.status,200);
  assert.match(absent.headers.get('cache-control'),/no-store/);
  assert.deepEqual(await absent.json(),{inventory:compare,github_billing_view:{reason:'denied'}});
  const monthlyCalls=()=>providerCalls.filter(c=>new URL(c.url).pathname.endsWith('/usage/summary')).length;
  const ask=()=>send('/api/v1/dashboard',token,{...six,'x-infra-view':'finops-v1'});
  assert.equal(monthlyCalls(),1);await ask();assert.equal(monthlyCalls(),1);
  billingMode='ok';
  const period=new Date(now*1000).toISOString().slice(0,7);
  await cache.delete('https://infra.hypercoding.dev/__infra-cache/github-usage/v2/'+period);
  const seen=await (await ask()).json(), usage=seen.github_billing_view.verified_monthly_summary;
  assert.deepEqual(seen.inventory,compare);
  assert.deepEqual([usage.period,usage.gross_amount,usage.discount_amount,usage.net_amount,usage.currency],
    [period,.96,.96,0,null]);
  assert(!JSON.stringify(seen).includes('private-marker'));
  assert.equal(monthlyCalls(),2);
  assert.equal(usage.amounts_reconcile,true);
  billingMode='unreconciled';
  const evict=()=>cache.delete('https://infra.hypercoding.dev/__infra-cache/github-usage/v2/'+period);
  for(const corrupt of [
    (s:string)=>new Response(s.replace('"grossAmount":7.902','"grossAmount":-7.902')),
    (s:string)=>new Response(s.replace('"netAmount":0','"netAmount":1e999')),
    (s:string)=>new Response(s.replace('"netAmount":0,','')),
    (s:string)=>new Response(s.replace('"netAmount":0','"netAmount":2,"netAmount":0')),
    (s:string)=>new Response(s.replace('"user":"'+GITHUB_OWNER+'"','"user":"fixture-other"')),
    (s:string)=>new Response(s.replace(/"month":\d+/,'"month":0')),
    (s:string)=>new Response(s,{headers:{link:'<https://example.invalid/p2>; rel="next"'}}),
    ()=>new Response(' '.repeat(1_048_577))
  ]){
    await evict();badMonthly=corrupt;
    assert.deepEqual(await (await ask()).json(),{inventory:compare,github_billing_view:{reason:'invalid_summary'}});
  }
  badMonthly=undefined;await evict();
  const reported=(await (await ask()).json()).github_billing_view.verified_monthly_summary;
  assert.deepEqual([reported.gross_amount,reported.discount_amount,reported.net_amount,reported.amounts_reconcile],
    [7.902,7.974,0,false]);
  assert.deepEqual(reported.groups,[{product:'Actions',sku:'actions_linux',unit_type:'minutes',quantity:1317,
    gross_amount:7.902,discount_amount:7.974,net_amount:0}]);
  assert.equal(compare.policy.new_jobs_allowed,false);
  assert.deepEqual(compare.reference,{basis:'owner_reported_workers_free',daily_requests:100000,
    reset_unix:midnight+86400,threshold_pct:null,verified_remaining:null,window_closed:true});
  const elevated=[...inventory];
  elevated[19]=90000;
  for(const sample of [elevated,inventory]){
    await seed({inventory:sample,days});
    const value=await (await send('/api/v1/dashboard',token,six)).json();
    assert.equal(value.reference.threshold_pct,sample===inventory?null:90);
    assert.equal(value.reference.verified_remaining,null);
  }
  const replace=(rows:number[][])=>seed({inventory,days:rows});
  for(const bad of [days[1],[days[0][0],1,2,0],[days[0][0],4294967296,0,0]]){
    await replace([bad,...days.slice(1)]);
    assert.equal((await send('/api/v1/dashboard',token,five)).status,503);
  }
  await replace(days);
  const result=await send('/api/v1/dashboard');
  const data=await result.json();
  assert.equal(data.counts.workers,11);
  assert.equal(data.counts.d1,null);
  assert.equal(data.counts.tunnels,0);
  assert.equal(data.stale,true);
  assert.equal(data.policy.actual_invoice_usd,null);
  assert.equal(data.policy.new_jobs_allowed,false);
  assert.equal(data.schema_version,2);
  const accept='application/vnd.infra.inventory.v3+json';
  const expanded=await (await send('/api/v1/dashboard',token,{accept})).json();
  assert.equal(expanded.schema_version,3);
  assert.deepEqual(expanded.github,{public:9,private:4,total:13,archived:2});
  assert.deepEqual(expanded.vercel,{projects:5,ready:3,failed:1,other:1,missing:0});
  assert.deepEqual(expanded.billing,{subscriptions:7,usage:'denied',credits:'denied',costs:'not_found'});
  assert.equal(expanded.policy.new_jobs_allowed,false);
  assert.equal((await send('/api/v1/dashboard','',{accept})).status,401);
  const latest=await (await send('/api/v1/dashboard',token,{accept:'application/vnd.infra.inventory.v4+json'})).json();
  assert.equal(latest.schema_version,4);
  assert.equal(latest.traffic.end-latest.traffic.start,43200);
  assert.equal(latest.traffic.account.requests,1234);
  assert.equal(latest.traffic.dashboard.errors,0);
  assert.equal(latest.policy.actual_invoice_usd,null);
  assert.equal(latest.policy.new_jobs_allowed,false);
  assert.equal('traffic' in expanded,false);
  const files=JSON.parse(readFileSync(root+'/assets.js','utf8').slice('export default '.length,-2));
  for(const path of ['/manifest.webmanifest','/service-worker.js','/offline.html','/offline.css',
    '/icons/icon-192.png','/icons/icon-512.png','/icons/maskable-192.png','/icons/maskable-512.png','/icons/apple-touch-icon.png'])
    assert(path in files,path);
  for(const path of Object.keys(files)){
    assert.equal((await send(path,'')).status,401);
    const r=await send(path);
    assert.equal(r.status,200);
    const [mime,body,encoding]=files[path];
    assert.equal(r.headers.get('content-type'),mime);
    const csp=r.headers.get('content-security-policy');
    assert.match(csp,/frame-ancestors 'none'/);
    if(path==='/service-worker.js'){
      // Revalidated on every update check; its own fetch() calls are same-origin only.
      assert.equal(r.headers.get('cache-control'),'private, no-cache');
      assert.match(csp,/default-src 'none'; connect-src 'self'/);
    } else assert.match(r.headers.get('cache-control'),/no-store/);
    if(mime.startsWith('text/html')) assert.match(csp,/worker-src 'self'; manifest-src 'self'/);
    if(encoding==='base64') assert(Buffer.from(await r.arrayBuffer()).equals(Buffer.from(body,'base64')),path);
    else assert.equal(await r.text(),body);
  }
  assert.match(files['/manifest.webmanifest'][0],/^application\/manifest\+json/);
  assert.equal(files['/icons/icon-512.png'][0],'image/png');
  assert.equal(calls,4);
  console.log('Workerd signed API, JWKS errors, denial and asset checks passed');
  storageReady=true;
  await cache.delete('https://infra.hypercoding.dev/__infra-cache/storage-v1/'+(now-now%86400));
  const observed=await (await send('/api/v1/storage')).json();
  assert.equal(observed.status,'observed'); assert.equal(observed.days.length,7);
  const browser=await chromium.launch();
  try {
    const page=await browser.newPage({serviceWorkers:'block'});
    const errors:string[]=[];
    let activityReads=0;
    let historyReads=0;
    page.on('pageerror',(e:Error)=>errors.push(e.message));
    page.on('console',(m:any)=>{if(m.type()==='error')errors.push(m.text())});
    await page.route('**/*',async (route:any)=>{
      const url=new URL(route.request().url());
      assert.equal(url.origin,origin);
      if(url.pathname==='/api/v1/machine-history')historyReads++;
      // The audit-only Activity screen should never request the duplicate provider reading.
      if(url.pathname==='/api/v1/activity'){
        activityReads++;
        return route.abort('blockedbyclient');
      }
      const headers=route.request().headers();
      const r=await send(url.pathname+url.search,token,{accept:headers.accept??'*/*',
        ...(headers['x-infra-view']?{'x-infra-view':headers['x-infra-view']}:{})});
      await route.fulfill({status:r.status,headers:Object.fromEntries(r.headers),body:Buffer.from(await r.arrayBuffer())});
    });
    await page.goto(origin+'/');
    const tabs=['Overview','Machines','Resources','FinOps','Activity'];
    await expect(page.getByRole('navigation').getByRole('link')).toHaveCount(tabs.length);
    for(const name of tabs){
      await page.getByRole('navigation').getByRole('link',{name,exact:true}).click();
      await expect(page.getByRole('heading',{name,exact:true})).toBeVisible();
      await expect(page.getByText('Provider inventory · Stale')).toBeVisible();
      await expect(page.getByText('Synthetic preview only')).toHaveCount(0);
      if(name==='Overview'){
        await expect(page.getByRole('heading',{name:'Machine status',exact:true})).toBeVisible();
        await expect(page.getByRole('heading',{name:'Needs attention',exact:true})).toBeVisible();
        await expect(page.getByRole('main').getByRole('link',{name:/Workers traffic/i})).toHaveAttribute('href','/finops/');
        assert.equal(historyReads,0,'Overview does not request hourly samples');
      }
      if(name!=='FinOps') await expect(page.getByRole('region',{name:'Workers history'})).toHaveCount(0);
      if(name==='Machines'){
        await expect(page.getByRole('region',{name:'Machine telemetry'}).getByText('41.5%',{exact:true})).toBeVisible();
        await expect(page.getByRole('heading',{name:'Preview a sample'})).toHaveCount(0);
        await expect.poll(()=>historyReads).toBe(1);
        if(process.env.INFRA_TEST_CAPTURE) await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'-machines.png'});
      }
      if(name==='Resources'){
        const resources=page.getByRole('table',{name:'Resources evidence'});
        await expect(resources.getByRole('row',{name:/Worker scripts 11/})).toBeVisible();
        await expect(resources.getByRole('row',{name:/D1 databases Unknown/})).toBeVisible();
        await expect(resources.getByRole('row',{name:/Private repositories 4/})).toBeVisible();
      }
      if(name==='Activity'){
        const audit=page.getByRole('region',{name:'Agent audit log'});
        await expect(audit).toContainText('Mac and VPS send machine samples, not audit events');
        await audit.locator('summary').filter({hasText:'recovered'}).click({timeout:5000});
        await expect(audit).toContainText(event.trace);
        await expect(page.getByRole('heading',{name:'Latest provider reading'})).toHaveCount(0);
        assert.equal(activityReads,0,'Activity only reads its audit data');
      }
      if(name==='FinOps'){
        const billing=page.getByRole('table',{name:'FinOps evidence'});
        await expect(billing.getByRole('row',{name:/Billing usage API Access denied/})).toBeVisible();
        await expect(billing.getByRole('row',{name:/Cloudflare credits API Access denied/})).toBeVisible();
        const monthly=page.getByRole('region',{name:'Monthly account usage'});
        await expect(monthly.getByRole('note')).toContainText('do not reconcile');
        await expect(monthly).toContainText(/Gross usage\s*7\.902/);
        await expect(monthly).toContainText(/Reported net\s*0/);
        const storage=page.getByRole('region',{name:'Storage analytics'});
        await expect(storage).toContainText('721');
        await storage.getByLabel('Storage metric').selectOption({label:'R2 operations'});
        await expect(storage).toContainText('21 R2 operations');
      }
      if(name==='FinOps') await expect(page.getByText(/invoice, available credits and actions balance are unknown/i)).toBeVisible();
    }
    assert.equal(historyReads,1,'only Machines fetched the history');
    for(const [legacy,next] of [['compute','resources/'],['projects','resources/'],['network','resources/'],['policies','']]){
      await page.goto(origin+'/'+legacy+'/');
      await expect(page).toHaveURL(origin+'/'+next);
      await expect(page.getByRole('heading',{name:next?'Resources':'Overview',exact:true})).toBeVisible();
    }
    if(process.env.INFRA_TEST_CAPTURE){
      await page.goto(origin+'/finops/');
      await expect(page.getByRole('region',{name:'Workers history'})).toBeVisible();
      await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'-wide.png'});
    }
    await page.setViewportSize({width:390,height:844});
    await page.goto(origin+'/resources/');
    await expect(page.getByRole('row',{name:/GitHub repositories 13/})).toBeVisible();
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await page.goto(origin+'/finops/');
    const graph=page.getByRole('region',{name:'Workers history'});
    await expect(graph).toContainText('3,435');
    const dailyRef=page.getByRole('region',{name:'Daily request reference'});
    await expect(dailyRef).toContainText('Past UTC day');
    await expect(dailyRef).toContainText('1.23%');
    if(process.env.INFRA_TEST_CAPTURE) await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'-small.png',fullPage:true});
    await graph.getByRole('button',{name:'7d',exact:true}).click();
    await expect(graph).toContainText('882');
    await graph.getByLabel('Traffic metric').selectOption({label:'Errors'});
    await expect(graph).toContainText('0 errors');
    await graph.getByText('Daily breakdown',{exact:false}).click();
    await expect(graph.getByRole('row')).toHaveCount(8);
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await page.goto(origin+'/machines/');
    await expect(page.getByRole('region',{name:'Machine telemetry'}).getByText('41.5%',{exact:true})).toBeVisible();
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    assert.deepEqual(errors,[]);
    console.log('Workerd with Chromium passed five private pages and four legacy bookmarks');
    // Only the isolated Miniflare cache. Let Overview itself trigger the inline refresh.
    providers='ok';
    providerCalls.length=0;
    await cache.delete(cacheKeys.data);
    await cache.delete(cacheKeys.lock);
    const reads:string[]=[];
    page.on('request',req=>{
      if(new URL(req.url()).pathname==='/api/v1/dashboard')reads.push(req.headers().accept);
    });
    await page.goto(origin+'/');
    const refresh=page.getByRole('button',{name:'Refresh evidence'});
    await expect(refresh).toBeDisabled();
    await expect(page.getByText('Provider inventory · Snapshot')).toBeVisible({timeout:15000});
    assert.deepEqual(reads,[six.accept]);
    const coldCalls=providerCalls.length;
    assert.equal(providerCalls.filter(c=>new URL(c.url).pathname==='/user').length,1);
    await refresh.click();
    await expect(refresh).toBeEnabled();
    await expect(page.getByText('Provider inventory · Snapshot')).toBeVisible();
    assert.deepEqual(reads,[six.accept,six.accept]);
    assert.equal(providerCalls.length,coldCalls,'warm refresh avoids provider calls');
  } finally {await browser.close();}
  const live=await send('/api/v1/dashboard',token,six);
  assert.equal(live.status,200);
  const liveText=await live.text();
  for(const secret of [CF_TOKEN,GH_TOKEN,'infra-dashboard','infrastructure','secret-project',account])
    assert(!liveText.includes(secret),'response leaks '+secret);
  const fresh=JSON.parse(liveText);
  assert.equal(fresh.stale,false);
  assert.deepEqual(fresh.counts,{workers:2,pages:1,d1:1,r2:0,zones:1,access:1,tunnels:1});
  assert.deepEqual(fresh.github,{public:1,private:1,archived:1,total:2},'collaborator repository not counted');
  assert.deepEqual(fresh.vercel,{projects:null,ready:null,failed:null,missing:null,other:null});
  assert.deepEqual(fresh.billing,{subscriptions:1,usage:'denied',credits:'denied',costs:'unknown'});
  assert.equal(fresh.traffic.account.requests,77);
  assert.equal(fresh.traffic.dashboard.requests,7);
  // notOlderThan 10 days: the 9 most recent complete days are retained, older ones are null.
  assert.equal(fresh.days.filter((d:unknown[])=>d[1]===null).length,21);
  assert.deepEqual(fresh.days[29].slice(1),[40,2,3]);
  assert.deepEqual(fresh.days[28].slice(1),[0,0,0]);
  assert(providerCalls.length<=31);
  for(const c of providerCalls)
    assert.equal(c.auth,'Bearer '+(new URL(c.url).host==='api.github.com'?GH_TOKEN:CF_TOKEN));
  // Served from cache now: no further provider calls within the hour.
  const count=providerCalls.length;
  assert.equal((await send('/api/v1/dashboard',token,six)).status,200);
  assert.deepEqual((await (await send('/api/v1/activity')).json()),[[fresh.observed_unix,77,1]]);
  assert.equal(providerCalls.length,count);
  const viewer=await chromium.launch();
  try {
    const page=await viewer.newPage({serviceWorkers:'block'});
    await page.route('**/*',async (route:any)=>{
      const url=new URL(route.request().url());
      const headers=route.request().headers();
      const r=await send(url.pathname+url.search,token,{accept:headers.accept??'*/*',
        ...(headers['x-infra-view']?{'x-infra-view':headers['x-infra-view']}:{})});
      await route.fulfill({status:r.status,headers:Object.fromEntries(r.headers),body:Buffer.from(await r.arrayBuffer())});
    });
    await page.goto(origin+'/finops/');
    await expect(page.getByText('Provider inventory · Snapshot')).toBeVisible();
    const graph=page.getByRole('region',{name:'Workers history'});
    await expect(graph).toContainText('Analytics retain 9 of 30 days');
    await expect(graph).toContainText('9 of 30 days available');
    await page.goto(origin+'/resources/');
    await expect(page.getByRole('row',{name:/Worker scripts 2/})).toBeVisible();
    await expect(page.getByText(/Vercel/i)).toHaveCount(0);
    assert.equal(providerCalls.length,count,'page loads are served from the cache');
  } finally {await viewer.close();}
  console.log('Live provider refresh, Cache API reuse and fail-closed checks passed');
} finally {await mf.dispose();}
