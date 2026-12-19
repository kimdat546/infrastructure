// Node 24: node --test apps/edge/live.test.ts. Mocked upstream APIs only; no network, no tokens.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {
  FRESH_SECONDS,GITHUB_OWNER,LiveError,MAX_PROVIDER_CALLS,boundedClient,cacheKeys,collect,liveRecord,
  readCached,refresh,resetForTests,retainedDays,type CacheLike,type LiveRecord
} from './live.ts';

const CF_TOKEN='cf-test-secret-'+'x'.repeat(24);
const GH_TOKEN='gh-test-secret-'+'y'.repeat(24);
const env={CF_READ_TOKEN:CF_TOKEN,GH_READ_TOKEN:GH_TOKEN};
const account='0123456789abcdef0123456789abcdef';
const DAY=86400;
const t=1_800_000_000-1_800_000_000%DAY+10*3600+123; // 10:02:03 UTC
const nowMs=t*1000;
const midnight=t-t%DAY;
const iso=(s:number)=>new Date(s*1000).toISOString().slice(0,10);

type Call={url:string;method:string;auth:string|null;body:any};
type Options={
  status?:Record<string,number>;          // path fragment -> HTTP status
  notOlderThan?:number; maxDuration?:number;
  historyErrors?:boolean; hang?:string; repos?:any[][]; graphqlCalls?:Call[];
};
function upstream(o:Options={}) {
  const calls:Call[]=[];
  const repoPages=o.repos??[[
    {id:1,name:'infrastructure',owner:{login:GITHUB_OWNER},visibility:'public',archived:false},
    {id:2,name:'private-one',owner:{login:GITHUB_OWNER},visibility:'private',archived:false},
    {id:3,name:'old',owner:{login:GITHUB_OWNER},visibility:'public',archived:true},
    // Collaborator / organization repositories must never be counted.
    {id:4,name:'someone-elses',owner:{login:'another-user'},visibility:'private',archived:false},
    {id:5,name:'org-repo',owner:{login:'some-org'},visibility:'public',archived:false},
  ]];
  const list=(result:unknown)=>Response.json({success:true,result,result_info:{page:1,total_pages:1}});
  const fetcher=async(url:string,init:RequestInit):Promise<Response>=>{
    const headers=new Headers(init.headers);
    const body=init.body?JSON.parse(String(init.body)):null;
    calls.push({url,method:init.method??'GET',auth:headers.get('authorization'),body});
    for (const [fragment,status] of Object.entries(o.status??{}))
      if (url.includes(fragment)) return Response.json({success:false,errors:[{message:'denied '+CF_TOKEN}]},{status});
    if (o.hang && url.includes(o.hang)) return new Promise((_,reject)=>
      init.signal?.addEventListener('abort',()=>reject(new DOMException('aborted','AbortError'))));
    const u=new URL(url);
    if (u.origin==='https://api.cloudflare.com') {
      const p=u.pathname.replace('/client/v4','').replace('/accounts/'+account,'');
      if (p==='/accounts') return list([{id:account,name:'Private account name'}]);
      if (p==='/workers/scripts') return list([{id:'infra-dashboard'},{id:'other-worker'},{id:'third'}]);
      if (p==='/pages/projects') return list([{id:'p1',name:'site'}]);
      if (p==='/d1/database') return list([{uuid:'d1',name:'db'},{uuid:'d2',name:'db2'}]);
      if (p==='/r2/buckets') return Response.json({success:true,result:{buckets:[{name:'bucket'}]}});
      if (p==='/zones') { assert.equal(u.searchParams.get('account.id'),account); return list([{id:'z',account:{id:account}}]); }
      if (p==='/access/apps') return list([{id:'a1'},{id:'a2'}]);
      if (p==='/cfd_tunnel') return list([]);
      if (p==='/subscriptions') return list([{id:'s1'}]);
      if (p==='/billing/usage') return Response.json({success:true,result:[]});
      if (p==='/billing/credits') return Response.json({success:false},{status:403});
      if (p==='/graphql') {
        o.graphqlCalls?.push(calls[calls.length-1]);
        if (body.query.includes('query Totals')) return Response.json({data:{viewer:{accounts:[{accountTag:account,
          settings:{workersInvocationsAdaptive:{enabled:true,notOlderThan:o.notOlderThan??31*DAY,maxDuration:o.maxDuration??31*DAY}},
          day:[{sum:{requests:1234,errors:3,subrequests:456}}],dashboard:[{sum:{requests:22,errors:0,subrequests:2}}]}]}}});
        if (o.historyErrors) return Response.json({data:null,errors:[{message:'quota'}]});
        const from=Date.parse(body.variables.start)/1000;
        const rows=[];
        for (let d=from;d<midnight;d+=DAY) if ((d/DAY)%5!==0)  // some days have no invocations
          rows.push({dimensions:{date:iso(d)},sum:{requests:100,errors:1,subrequests:7}});
        return Response.json({data:{viewer:{accounts:[{accountTag:account,days:rows}]}}});
      }
    }
    if (u.origin==='https://api.github.com') {
      if (u.pathname==='/user') return Response.json({login:GITHUB_OWNER,plan:{name:'free'}});
      if (u.pathname==='/user/repos') return Response.json(repoPages[Number(u.searchParams.get('page'))-1]??[]);
    }
    return new Response('unexpected',{status:599});
  };
  return {fetcher,calls};
}
function memoryCache() {
  const store=new Map<string,string>();
  const cache:CacheLike&{store:Map<string,string>;puts:string[]}={
    store,puts:[],
    async match(key){const v=store.get(key);return v===undefined?undefined:new Response(v);},
    async put(key,response){cache.puts.push(key);store.set(key,await response.text());}
  };
  return cache;
}
const secretFree=(text:string)=>{
  assert(!text.includes(CF_TOKEN) && !text.includes(GH_TOKEN),'token leaked');
  for (const name of ['infra-dashboard','infrastructure','private-one','Private account name','other-worker'])
    assert(!text.includes(name),'name leaked: '+name);
};

test('success: 25-value inventory, owner-only repositories, scoped auth headers', async()=>{
  const {fetcher,calls}=upstream();
  const record=await collect(env,fetcher,nowMs);
  assert.deepEqual(record.inventory,[t,3,1,2,1,1,2,0,2,1,1,-1,-1,-1,-1,1,1,0,-1,1234,3,456,22,0,2]);
  assert.equal(record.days.length,30);
  record.days.forEach((d,i)=>{
    assert.equal(d[0],midnight-(30-i)*DAY);
    assert.deepEqual(d.slice(1),(d[0]/DAY)%5===0?[0,0,0]:[100,1,7]);
  });
  assert(calls.length<=MAX_PROVIDER_CALLS);
  for (const c of calls) {
    const host=new URL(c.url).host;
    assert(!c.url.includes(CF_TOKEN) && !c.url.includes(GH_TOKEN));
    assert.equal(c.auth,host==='api.cloudflare.com'?'Bearer '+CF_TOKEN:'Bearer '+GH_TOKEN);
    assert(['api.cloudflare.com','api.github.com'].includes(host));
  }
  secretFree(JSON.stringify(record));
});

test('free-plan retention shorter than 30 days: older days are unknown (-1), never zero', async()=>{
  const graphqlCalls:Call[]=[];
  const {fetcher}=upstream({notOlderThan:8*DAY+3600,graphqlCalls});
  const record=await collect(env,fetcher,nowMs);
  // 8 days + 1 h back from 10:02 UTC still covers only 7 complete days.
  assert.equal(record.days.filter(d=>d[1]===-1).length,23);
  record.days.slice(0,23).forEach(d=>assert.deepEqual(d.slice(1),[-1,-1,-1]));
  record.days.slice(23).forEach(d=>assert(d[1]>=0));
  const history=graphqlCalls.find(c=>c.body.query.includes('query History'));
  assert.equal(history?.body.variables.start,new Date((midnight-7*DAY)*1000).toISOString().slice(0,19)+'Z');
  assert.equal(retainedDays(t,31*DAY,31*DAY),30);
  assert.equal(retainedDays(t,31*DAY,7*DAY),7);
  assert.equal(retainedDays(t,3600,31*DAY),0);
  assert.throws(()=>retainedDays(t,-1,1),LiveError);
  // No retained day: no history query at all, all days unknown.
  const none:Call[]=[];
  const zero=await collect(env,upstream({notOlderThan:3600,graphqlCalls:none}).fetcher,nowMs);
  assert(zero.days.every(d=>d[1]===-1));
  assert.equal(none.length,1);
});

test('401/403 and malformed scope fail the whole refresh with a fixed code', async()=>{
  for (const [fragment,status,code] of [
    ['/workers/scripts',401,'cloudflare:workers:401'],['/accounts?',403,'cloudflare:accounts:403'],
['api.github.com/user',403,'github:user:403'],
    ['/user/repos',401,'github:repos:401'],['/graphql',403,'cloudflare:graphql_totals:403'],
  ] as const) {
    await assert.rejects(collect(env,upstream({status:{[fragment]:status}}).fetcher,nowMs),(e:unknown)=>{
      assert(e instanceof LiveError);
      assert.equal(e.code,code);
      secretFree(e.message+' '+e.code);
      return true;
    });
  }
  // Billing endpoints are probes: a denied probe is reported, not fatal.
  const record=await collect(env,upstream({status:{'/billing/usage':500}}).fetcher,nowMs);
  assert.deepEqual(record.inventory.slice(16,18),[-1,0]);
  // Wrong GitHub identity or missing project repository.
  await assert.rejects(collect(env,upstream({repos:[[{id:1,name:'x',owner:{login:GITHUB_OWNER},visibility:'public',archived:false}]]}).fetcher,nowMs),
    {code:'github:repos:scope'});
  await assert.rejects(collect({CF_READ_TOKEN:CF_TOKEN},upstream().fetcher,nowMs),{code:'config:tokens'});
  await assert.rejects(collect(env,upstream().fetcher,(midnight+30)*1000),{code:'clock:first_minute'});
});

test('timeout and partial failure', async()=>{
  await assert.rejects(collect(env,upstream({hang:'/d1/database'}).fetcher,nowMs,20),{code:'cloudflare:d1:timeout'});
  await assert.rejects(collect(env,upstream({historyErrors:true}).fetcher,nowMs),{code:'cloudflare:graphql_history:200'});
});

test('subrequests are bounded per refresh', async()=>{
  const call=boundedClient(async()=>Response.json({}),Date.now()+10_000);
  for (let i=0;i<MAX_PROVIDER_CALLS;i++) await call('https://api.github.com/x',{},'github:x');
  await assert.rejects(call('https://api.github.com/x',{},'github:x'),{code:'budget:subrequests'});
  // Endless repository pages stop at the page cap, well inside the budget.
  const page=Array.from({length:100},(_,i)=>({id:i+1,name:i?'r'+i:'infrastructure',owner:{login:GITHUB_OWNER},visibility:'public',archived:false}));
  const pages=Array.from({length:12},(_,p)=>page.map(r=>({...r,id:r.id+p*100})));
  const {fetcher,calls}=upstream({repos:pages});
  await assert.rejects(collect(env,fetcher,nowMs),{code:'github:repos:incomplete'});
  assert(calls.length<=MAX_PROVIDER_CALLS);
});

const accept=()=>true;
test('cache: miss refreshes inline, hit serves without upstream calls', async()=>{
  resetForTests();
  const cache=memoryCache();
  const {fetcher,calls}=upstream();
  const logs:string[]=[];
  const first=await liveRecord({env,cache,fetcher,accept,nowMs:()=>nowMs,log:m=>logs.push(m)});
  assert.equal(first?.inventory[0],t);
  assert(cache.store.has(cacheKeys.data) && cache.store.has(cacheKeys.lock));
  secretFree([...cache.store.values()].join('\n'));
  const used=calls.length;
  const again=await liveRecord({env,cache,fetcher,accept,nowMs:()=>nowMs+(FRESH_SECONDS-1)*1000});
  assert.deepEqual(again,first);
  assert.equal(calls.length,used,'fresh hit makes no upstream call');
  assert.deepEqual(logs,[]);
});

test('cache: stale record is served immediately and refreshed in waitUntil', async()=>{
  resetForTests();
  const cache=memoryCache();
  const old:LiveRecord={inventory:[t-2*3600,...Array(24).fill(0)],days:[]};
  cache.store.set(cacheKeys.data,JSON.stringify({...old,days:Array.from({length:30},(_,i)=>[midnight-(30-i)*DAY,0,0,0])}));
  const pending:Promise<unknown>[]=[];
  const {fetcher,calls}=upstream();
  const served=await liveRecord({env,cache,fetcher,accept,nowMs:()=>nowMs,ctx:{waitUntil:p=>pending.push(p)}});
  assert.equal(served?.inventory[0],t-2*3600,'stale value served without waiting');
  assert.equal(pending.length,1);
  await Promise.all(pending);
  assert(calls.length>0);
  assert.equal((await readCached(cache))?.inventory[0],t,'background refresh replaced the record');
});

test('cache: upstream failure keeps the last value; nothing cached fails closed; no secret in logs', async()=>{
  resetForTests();
  const cache=memoryCache();
  const logs:string[]=[];
  const good=await collect(env,upstream().fetcher,nowMs-3*3600*1000);
  cache.store.set(cacheKeys.data,JSON.stringify(good));
  const failing=upstream({status:{'/workers/scripts':401}});
  const pending:Promise<unknown>[]=[];
  const served=await liveRecord({env,cache,fetcher:failing.fetcher,accept,nowMs:()=>nowMs,
    ctx:{waitUntil:p=>pending.push(p)},log:m=>logs.push(m)});
  assert.deepEqual(served,good);
  await Promise.all(pending);
  assert.deepEqual(await readCached(cache),good,'failed refresh never replaces the cached record');
  assert.deepEqual(logs,['live_data_refresh_failed cloudflare:workers:401']);
  // Lock: a second request within RETRY_SECONDS does not call upstream again.
  const before=failing.calls.length;
  await liveRecord({env,cache,fetcher:failing.fetcher,accept,nowMs:()=>nowMs,ctx:{waitUntil:p=>pending.push(p)},log:m=>logs.push(m)});
  await Promise.all(pending);
  assert.equal(failing.calls.length,before);

  resetForTests();
  const empty=memoryCache();
  assert.equal(await liveRecord({env,cache:empty,fetcher:upstream({status:{'/user/repos':403}}).fetcher,accept,
    nowMs:()=>nowMs,log:m=>logs.push(m)}),null);
  assert.equal(empty.store.has(cacheKeys.data),false);
  // A record rejected by the Rust/Wasm check is never cached.
  resetForTests();
  const rejected=memoryCache();
  assert.equal(await liveRecord({env,cache:rejected,fetcher:upstream().fetcher,accept:()=>false,nowMs:()=>nowMs,log:m=>logs.push(m)}),null);
  assert.equal(rejected.store.has(cacheKeys.data),false);
  assert.equal(logs.at(-1),'live_data_refresh_failed record:rejected');
  secretFree(logs.join('\n'));
  // Corrupt cache entries are ignored rather than served.
  const corrupt=memoryCache();
  corrupt.store.set(cacheKeys.data,'{"inventory":[1],"days":[]}');
  assert.equal(await readCached(corrupt),null);
});

test('concurrent requests share one refresh per isolate', async()=>{
  resetForTests();
  const cache=memoryCache();
  const {fetcher,calls}=upstream();
  const [a,b]=await Promise.all([1,2].map(()=>refresh({env,cache,fetcher,accept,nowMs:()=>nowMs})));
  assert.deepEqual(a,b);
  assert.equal(calls.filter(c=>c.url.endsWith('/accounts?per_page=50')).length,1);
});

test('shared decoder: retention nulls only before data, deployments all-or-nothing unknown', async()=>{
  const {decode}=await import('../dashboard/src/lib/private-api.ts');
  const day=(i:number,n:number|null)=>[midnight-(30-i)*DAY,n,n===null?null:0,n===null?null:0];
  const base={schema_version:5,source:'provider_inventory',observed_unix:t,stale:false,
    counts:{workers:1,pages:0,d1:null,r2:1,zones:1,access:1,tunnels:0},
    github:{public:1,private:1,archived:0,total:2},
    vercel:{projects:null,ready:null,failed:null,missing:null,other:null},
    billing:{subscriptions:null,usage:'denied',credits:'unknown',costs:'unknown'},
    policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false},
    traffic:{start:midnight,end:t-t%60,account:{requests:5,errors:0,subrequests:0},dashboard:{requests:1,errors:0,subrequests:0}},
    days:Array.from({length:30},(_,i)=>day(i,i<21?null:3))};
  assert.equal(decode(base).schema_version,5);
  assert.throws(()=>decode({...base,days:base.days.map((d,i)=>i===25?day(i,null):d)}),/daily totals/);
  assert.throws(()=>decode({...base,days:base.days.map((d,i)=>i===25?[d[0],null,0,0]:d)}),/daily totals/);
  assert.throws(()=>decode({...base,vercel:{projects:null,ready:0,failed:null,missing:null,other:null}}),/deployment/);
  assert.equal(decode({...base,vercel:{projects:2,ready:1,failed:0,missing:0,other:1}}).schema_version,5);
});
