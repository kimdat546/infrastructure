// Node 24 offline providers; all repository/object/account identifiers below are synthetic.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {registerHooks} from 'node:module';
import {GITHUB_OWNER as owner} from './live.ts';
const hooks=registerHooks({resolve(s,c,next){
  if((c.parentURL?.endsWith('/services.ts')||c.parentURL?.endsWith('/hourly-evidence.ts'))&&
    ['./hourly-evidence','./live'].includes(s))return next(s+'.ts',c);
  return next(s,c);
}});
const {servicesRead}=await import('./services.ts');
hooks.deregister();

const ms=Date.parse('2026-12-24T20:00:00Z'),now=ms/1000,env={GH_READ_TOKEN:'fixture-gh',CF_READ_TOKEN:'fixture-cf'};
const account='0'.repeat(32),priv=owner+'/fixture-private',pub=owner+'/fixture-public',repo=owner+'/infrastructure';
const run={id:42,run_attempt:2,head_branch:'main',event:'push',path:'.github/workflows/ci.yml',repository:{full_name:repo},status:'completed',conclusion:'success'};
const done='2026-12-23T01:02:03Z', uploaded='2026-12-24T06:34:56.123Z',key='recent/20261221T123456Z-000000000000001a.cms';
const publicCI={state:'success',finished_unix:Date.parse(done)/1000},publicBackup={last_success_unix:Math.floor(Date.parse(uploaded)/1000)};
const line=(repositoryName=priv,quantity=12)=>({repositoryName,date:'2026-12-22T00:00:00Z',product:'actions',sku:'Actions Linux',quantity,unitType:'Minutes',
  grossAmount:.072,discountAmount:.08,netAmount:0,pricePerUnit:.006});
const objects=(rows:any[],more=false,cursor?:string)=>({success:true,errors:[],messages:[],result:rows,...(more?{result_info:{is_truncated:true,per_page:100,...(cursor?{cursor}:{})}}:{})});
type Tweak=(u:URL,data:any,init:RequestInit)=>any;
function harness(tweak:Tweak=(_u,d)=>d){
  const calls:string[]=[],vals=new Map<string,string>();
  const cache={match:async(k:string)=>vals.has(k)?new Response(vals.get(k)):undefined,put:async(k:string,r:Response)=>{vals.set(k,await r.text());}};
  let time=ms;
  const fetcher=async(i:string|URL|Request,init?:RequestInit)=>{
    const u=new URL(String(i));calls.push(u.pathname+u.search);
    assert.equal(init?.method,'GET');assert.equal(init.redirect,'manual');assert.equal(init.cache,'no-store');
    const cf=u.origin==='https://api.cloudflare.com';
    assert(cf||u.origin==='https://api.github.com');assert.equal(new Headers(init.headers).get('authorization'),'Bearer '+(cf?env.CF_READ_TOKEN:env.GH_READ_TOKEN));
    let d:any;
    if(u.pathname==='/users/'+owner+'/settings/billing/usage')
      d={usageItems:[line(),{...line(),sku:'Actions Windows',quantity:7},line(pub,999),{...line(),sku:'Actions storage',unitType:'GigabyteHours',quantity:.5}]};
    else if(u.pathname==='/user')d={login:owner,plan:{name:'pro'},profile:'private-profile-marker'};
    else if(([priv,pub,owner+'/another-private',owner+'/another-public'].includes(u.pathname.slice(7))||
      /^budget-[0-9]+-private$/.test(u.pathname.split('/').at(-1)??''))&&u.pathname.startsWith('/repos/'+owner+'/'))
      d={full_name:u.pathname.slice(7),visibility:u.pathname.endsWith('private')?'private':'public',private:u.pathname.endsWith('private')};
    else if(u.pathname==='/repos/'+repo+'/actions/workflows/ci.yml/runs'){
      assert.equal(u.search,'?branch=main&event=push&per_page=1');d={total_count:4,workflow_runs:[run]};
    }else if(u.pathname==='/repos/'+repo+'/actions/runs/42/attempts/2/jobs')
      d={total_count:1,jobs:[{id:1,run_id:42,status:'completed',completed_at:done}]};
    else if(u.pathname==='/client/v4/accounts')d={success:true,result:[{id:account}],result_info:{total_count:1}};
    else if(u.pathname==='/client/v4/accounts/'+account+'/r2/buckets/vaultwarden-backups/objects'){
      assert.equal(u.searchParams.get('prefix'),'recent/');
      d=objects([{key:'recent/lock-test-do-not-read'},{key:'recent/unrelated'},{key,last_modified:uploaded}]);
    }else throw Error('unexpected provider path');
    d=await tweak(u,d,init);return d instanceof Response?d:Response.json(d);
  };
  return {calls,vals,time:(t:number)=>{time=t;},read:(timeout=1000,e=env)=>servicesRead(e,cache,fetcher,()=>time,timeout)};
}
test('services projects only raw private runner minutes, last job finish and actual upload time',async()=>{
  const h=harness(),s=await h.read();
  assert.deepEqual(s,{observed_unix:now,actions:{private_minutes:19,compute_used_usd:.144,compute_included_usd:18},ci:publicCI,backup:publicBackup,
    expiries:[{id:'hosting',date:'2027-08-18'},{id:'vps',date:'2027-11-29'}]});
  const n=h.calls.length;assert.equal(n,8);await h.read();assert.equal(h.calls.length,n);
  for(const forbidden of [pub,priv,account,key,env.GH_READ_TOKEN,env.CF_READ_TOKEN,'/infrastructure','lock-test','private-profile-marker','"name":"pro"'])
    assert(!JSON.stringify([s,...h.vals.keys(),...h.vals.values()]).includes(forbidden));
});
test('zero requires affirmative usage evidence; empty report/month is unknown, independent plan still known',async()=>{
  for(const [rows,expected] of [[[line(pub,100)],0],[[{...line(priv,0),grossAmount:0}],0],[[],null],[[{...line(),date:'2026-11-30'}],null]] as const){
    const s=await harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:rows,plan:{name:'pro'}}:d).read();
    assert.deepEqual(s.actions,{private_minutes:expected,compute_used_usd:expected,compute_included_usd:18});
  }
});
for(const [name,path] of [['actions','/settings/billing/usage'],['ci','/ci.yml/runs'],['backup','/objects']] as const){
  for(const failure of [401,403,'timeout','bad-json','oversized','redirect'] as const){
    test('services: '+name+' '+failure+' isolated, no retry or raw error',async()=>{
      const h=harness((u,d,init)=>{
        if(!u.pathname.endsWith(path))return d;
        if(failure==='timeout')return new Promise((_ok,no)=>init.signal!.addEventListener('abort',()=>no(Error('private failure'))));
        if(failure==='oversized')return new Response('{}',{headers:{'content-length':String(4*1024*1024+1)}});
        if(failure==='redirect')return new Response(null,{status:302,headers:{location:'https://invalid.test'}});
        if(failure==='bad-json')return new Response('private failure');
        return new Response('private failure',{status:failure});
      });
      const s=await h.read(30);
      assert.deepEqual(s.actions,{private_minutes:name==='actions'?null:19,compute_used_usd:name==='actions'?null:.144,compute_included_usd:18});
      assert.deepEqual(s.ci,name==='ci'?{state:null,finished_unix:null}:publicCI);
      assert.deepEqual(s.backup,name==='backup'?{last_success_unix:null}:publicBackup);
      assert.equal(h.calls.filter(c=>c.split('?')[0].endsWith(path)).length,1);
      assert(!JSON.stringify([s,...h.vals.values()]).includes('private failure'));
    });
  }
}
test('services R2: follow opaque cursor; ignore lock test, wrong names and other metadata',async()=>{
  const h=harness((u,d)=>!u.pathname.endsWith('/objects')?d:!u.searchParams.has('cursor')?
    objects([{key,last_modified:done}],true,'next/1 + ='):u.searchParams.get('cursor')==='next/1 + ='?d:{});
  const s=await h.read();assert.deepEqual(s.backup,publicBackup);assert.equal(h.calls.filter(c=>c.includes('/objects?')).length,2);
});
test('R2: a short final page needs no result_info, but a full unmarked page is ambiguous',async()=>{
  for(const count of [6,100]){
    const page=objects(Array.from({length:count},(_,i)=>i===0?{key,last_modified:uploaded}:{key:'recent/lock-test-'+i}));
    const h=harness((u,d)=>u.pathname.endsWith('/objects')?page:d);
    assert.equal((await h.read()).backup.last_success_unix,count===6?publicBackup.last_success_unix:null);
    assert.equal(h.calls.filter(c=>c.includes('/objects?')).length,1);
  }
});
test('never use partial R2 results, invalid date, other prefix, repeated cursor, or unproved empty list',async()=>{
  for(const d of [objects([{key,last_modified:done}],true),objects([{key,last_modified:done}],true,'cycle'),
    ...[{},null,3,[],{is_truncated:0}].map(result_info=>({success:true,result:[{key,last_modified:done}],result_info})),objects([{key,last_modified:'2026-02-31T12:00:00Z'}]),
    objects([{key:'monthly/other'}]),objects([]),objects([{key:'recent/lock-test-one'}])]){
    assert.equal((await harness((u,v)=>u.pathname.endsWith('/objects')?d:v).read()).backup.last_success_unix,null);
  }
});
test('metrics for latest main CI only; known status remains usable if job evidence is incomplete',async()=>{
  for(const [change,expected] of [[{status:'queued',conclusion:null},'running'],[{conclusion:'timed_out'},'failure'],
    [{status:'surprise'},null],[{conclusion:'neutral'},null],[{head_branch:'topic'},null],[{event:'pull_request'},null],[{path:'other.yml'},null]] as const){
    const s=await harness((u,d)=>u.pathname.endsWith('/ci.yml/runs')?{...d,workflow_runs:[{...run,...change}]}:d).read();
    assert.equal(s.ci.state,expected);assert.equal(s.ci.finished_unix,expected==='failure'?publicCI.finished_unix:null);
  }
  for(const data of [{total_count:2,jobs:[]},{total_count:1,jobs:[{id:1,run_id:43,status:'completed',completed_at:done}]}]){
    const s=await harness((u,d)=>u.pathname.endsWith('/jobs')?data:d).read();
    assert.deepEqual(s.ci,{state:'success',finished_unix:null});
  }
});
test('services reads all pages of the exact CI attempt, not updated_at',async()=>{
  const job=(id:number)=>({id,run_id:run.id,status:'completed',completed_at:id===101?uploaded:done});
  const h=harness((u,d)=>!u.pathname.endsWith('/jobs')?d:{total_count:101,jobs:u.searchParams.get('page')==='1'?
    Array.from({length:100},(_,i)=>job(i+1)):[job(101)]});
  assert.deepEqual((await h.read()).ci,{state:'success',finished_unix:publicBackup.last_success_unix});
});
test('billing rejects duplicate keys, wrong scope, missing visibility, oversized enumeration, partial report',async()=>{
  const dup=line();
  for(const rows of [[dup,dup],[{...dup,repositoryName:undefined}],[{...dup,repositoryName:'other/fixture'}],
    [{...dup,quantity:-1}],[{...dup,unitType:'mystery'}],[{...dup,date:'2026-12-32'}],
    Array.from({length:15},(_,i)=>line(owner+'/r'+i,1))]){
    const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:rows}:d);
    assert.equal((await h.read()).actions.private_minutes,null);
    assert(!h.calls.some(c=>c.startsWith('/repos/'+owner+'/r')));
  }
  for(const response of [{full_name:'wrong/name',private:true,visibility:'private'},
    {full_name:priv,private:true,visibility:'public'},new Response(null,{status:404})])
    assert.equal((await harness((u,d)=>u.pathname==='/repos/'+priv?response:d).read()).actions.private_minutes,null);
  assert.equal((await harness((u,d)=>u.pathname.endsWith('/usage')?Response.json(d,{headers:{link:'<next>; rel="next"'}}):d).read()).actions.private_minutes,null);
});
test('null lasts under five minutes; healthy services stay cached one hour; portal changes month at UTC midnight',async()=>{
  let failed=true;
  const h=harness((u,d)=>u.pathname.endsWith('/usage')&&failed?new Response(null,{status:403}):d);
  assert.equal((await h.read()).actions.private_minutes,null);const n=h.calls.length;
  failed=false;h.time(ms+299000);assert.equal((await h.read()).actions.private_minutes,null);assert.equal(h.calls.length,n);
  h.time(ms+300000);assert.equal((await h.read()).actions.private_minutes,19);assert.equal(h.calls.length,n+3);
  h.time(ms+3599000);await h.read();assert.equal(h.calls.length,n+3);
  h.time(ms+3600000);await h.read();assert.equal(h.calls.length,n+8);
  h.time(Date.parse('2027-01-01T00:00:01Z'));assert.equal((await h.read()).actions.private_minutes,null);
  assert(h.calls.some(c=>c.endsWith('?year=2027&month=1')));
});
test('bounded total calls incl pagination; disjoint budgets; no object GET; never use partial newest',async()=>{
  let pages=0;const h=harness((u,d)=>!u.pathname.endsWith('/objects')?d:objects([{key,last_modified:done}],true,'next-'+(++pages)));
  const s=await h.read();assert.equal(pages,8);assert.equal(s.backup.last_success_unix,null);assert.deepEqual(s.ci,publicCI);
  assert.equal(s.actions.private_minutes,19);assert(h.calls.length+9<50);
});
test('services: absent tokens never fetch; concurrent readers share pending evidence',async()=>{
  const h=harness();const s=await h.read(1000,{GH_READ_TOKEN:'',CF_READ_TOKEN:''});
  assert.equal(h.calls.length,0);assert.deepEqual(s.actions,{private_minutes:null,compute_used_usd:null,compute_included_usd:null});assert.equal(s.backup.last_success_unix,null);assert.equal(s.ci.state,null);
  const healthy=harness();await Promise.all([healthy.read(),healthy.read()]);assert.equal(healthy.calls.length,8);
});

test('true sanitized billing shape: UTC timestamp, bare names, lower-case product, capitalized units, four repo lookups',async()=>{
  const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:[
    line('fixture-private',12),
    line(owner+'/another-private',23),
    line('fixture-public',95),
    line('another-public',64),
    {...line('Fixture-Private',8),date:'2026-12-23'},
    {...line('fixture-private',.25),sku:'Actions storage',unitType:'GigabyteHours'}
  ]}:d);
  const s=await h.read();
  assert.deepEqual(s.actions,{private_minutes:43,compute_used_usd:.216,compute_included_usd:18});
  for(const name of ['fixture-private','fixture-public','another-private','another-public'])
    assert.equal(h.calls.filter(c=>c==='/repos/'+owner+'/'+name).length,1);
  for(const forbidden of ['private-profile-marker','fixture-private','another-private','fixture-public','another-public'])
    assert(!JSON.stringify([s,...h.vals.values()]).includes(forbidden));
});
test('normalized duplicate across date, SKU and repo aliases and invalid numeric evidence fail closed',async()=>{
  const dup=line('fixture-private');
  const invalid=[
    [dup,{...dup,date:'2026-12-22',repositoryName:owner.toUpperCase()+'/Fixture-Private',sku:'actions linux'}],
    [{...dup,date:'2026-12-22T24:00:00Z'}],
    [{...dup,date:'2026-12-22T00:00:60Z'}],
    [{...dup,date:'2026-12-22T00:00:00+07:00'}],
    [{...dup,date:'2026-11-30T00:00:00Z'}],
    [{...dup,repositoryName:'some-other-owner/fixture-private'}],
    [{...dup,repositoryName:'../../other'}],
    [{...dup,quantity:1.5}],
    [{...dup,sku:'Actions storage',unitType:'Minutes'}],
    ...['pricePerUnit','grossAmount','discountAmount','netAmount'].flatMap(field=>[
      [{...dup,[field]:undefined}],[{...dup,[field]:-1}],[{...dup,[field]:'0'}]
    ])
  ];
  for(const rows of invalid){
    const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:rows}:d);
    assert.equal((await h.read()).actions.private_minutes,null);
    assert(!h.calls.some(c=>c==='/repos/'+priv));
  }
});
test('independent /user plan evidence supplies documented monetary allowance without erasing usage',async()=>{
  for(const response of [{login:owner,plan:{name:'free'}},{login:owner,plan:{name:'pro'}},
    {login:owner,plan:{name:'future-unverified'}},{login:owner,plan:null},{login:owner},{login:'other',plan:{name:'free'}},
    new Response('private-profile-marker',{status:401}),new Response('private-profile-marker',{status:403}),new Response('bad JSON')]){
    const h=harness((u,d)=>u.pathname==='/user'?response:u.pathname.endsWith('/usage')?{usageItems:[line('fixture-private',20)]}:d);
    const s=await h.read(),included=!(response instanceof Response)&&response.login===owner?
      response.plan?.name==='free'?12:response.plan?.name==='pro'?18:null:null;
    assert.deepEqual(s.actions,{private_minutes:20,compute_used_usd:.072,compute_included_usd:included});
    assert.equal(h.calls.filter(c=>c==='/user').length,1);
    for(const marker of ['private-profile-marker','future-unverified','"name":"free"','"name":"pro"'])
      assert(!JSON.stringify([s,...h.vals.values()]).includes(marker));
  }
});
test('plan failures retry after 5 minutes without refetching the successful monthly usage',async()=>{
  let failed=true;
  const h=harness((u,d,init)=>u.pathname==='/user'&&failed?
    new Promise((_ok,no)=>init.signal!.addEventListener('abort',()=>no(Error('private failure')))):d);
  assert.deepEqual((await h.read(30)).actions,{private_minutes:19,compute_used_usd:.144,compute_included_usd:null});
  failed=false;h.time(ms+299000);await h.read();assert.equal(h.calls.filter(c=>c==='/user').length,1);
  h.time(ms+300000);assert.equal((await h.read()).actions.compute_included_usd,18);assert.equal(h.calls.filter(c=>c==='/user').length,2);
  assert.equal(h.calls.filter(c=>c.includes('/settings/billing/usage?')).length,1);
});

test('full allowed enumeration budget including the separate plan check stays under 50 subrequests',async()=>{
  const h=harness((u,d)=>{
    if(u.pathname.endsWith('/usage'))return {usageItems:Array.from({length:14},(_,i)=>line('budget-'+i+'-private',1))};
    if(u.pathname.endsWith('/jobs')){
      const page=Number(u.searchParams.get('page'));
      return {total_count:400,jobs:Array.from({length:100},(_,i)=>({id:(page-1)*100+i+1,
        run_id:42,status:'completed',completed_at:done}))};
    }
    if(u.pathname.endsWith('/objects')){
      const page=Number(u.searchParams.get('cursor')??1);
      return objects([{key,last_modified:uploaded}],page<8,String(page+1));
    }
    return d;
  });
  const s=await h.read();
  assert.deepEqual(s.actions,{private_minutes:14,compute_used_usd:1.008,compute_included_usd:18});
  assert.deepEqual(s.ci,publicCI);
  assert.deepEqual(s.backup,publicBackup);
  assert.equal(h.calls.length,30);
  assert.equal(h.vals.size,4);
  assert.equal(h.calls.length+2*h.vals.size+1,39);
});

test('gross decimal compute sums exact decimal values, rounds only once, and excludes public and storage',async()=>{
  const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:[
    {...line('fixture-private',125),grossAmount:.1,discountAmount:.5,netAmount:0},
    {...line('fixture-private',205),grossAmount:.2,sku:'Actions Windows'},
    {...line('fixture-private',1),grossAmount:4e-7,sku:'Actions macOS'},
    {...line('fixture-private',1),date:'2026-12-23',grossAmount:4e-7},
    {...line('fixture-public',777),grossAmount:99},
    {...line('fixture-private',999),sku:'Actions storage',unitType:'GigabyteHours',grossAmount:1000}
  ]}:d);
  assert.deepEqual((await h.read()).actions,{private_minutes:332,compute_used_usd:.300001,compute_included_usd:18});
  for(const [gross,want] of [[0,0],[.0000005,.000001],[.12345649,.123456],[.1234565,.123457],[Number.MAX_VALUE,null]]){
    const result=await harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:[{...line(),grossAmount:gross}]}:d).read();
    assert.deepEqual(result.actions,{private_minutes:12,compute_used_usd:want,compute_included_usd:18});
  }
});
const sandbox=(sku:string,unitType:string,grossAmount:number)=>({...line(),product:'sandbox',repositoryName:undefined,
  sku,unitType,grossAmount});
test('only documented cloud sandbox compute/memory join the shared compute estimate; snapshot and separate product usage do not',async()=>{
  const rows=[line('fixture-private',21),sandbox('sandbox_linux','vCPUSeconds',.003),
    sandbox('Sandboxes for GitHub Copilot: Memory','GiB second',.0040004),
    sandbox('sandbox_snapshot','GiBMonths',500),
    {...line(),product:'codespaces',sku:'codespaces_compute_d2',unitType:'CoreHours',grossAmount:123},
    {...line(),product:'copilot',sku:'copilot_ai_credit',unitType:'Credits',grossAmount:456}];
  const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:rows}:d);
  assert.deepEqual((await h.read()).actions,{private_minutes:21,compute_used_usd:.079,compute_included_usd:18});
  assert.equal(h.calls.filter(c=>c.startsWith('/repos/'+owner+'/fixture-private')).length,1);
});
test('unclassifiable additional compute retains known private minutes and nulls only the USD estimate',async()=>{
  const unknown=[
    {...line(),product:'undocumented-product'},
    sandbox('sandbox_future','vCPUSeconds',.003),
    sandbox('sandbox_linux','unknown-unit',.003),
    {...sandbox('sandbox_linux','vCPUSeconds',.003),repositoryName:'another/fixture'},
    {...sandbox('sandbox_linux','vCPUSeconds',.003),grossAmount:undefined},
    {...sandbox('sandbox_linux','vCPUSeconds',.003),organizationName:'some-org'}
  ];
  for(const extra of unknown){
    const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:[line(),extra]}:d);
    assert.deepEqual((await h.read()).actions,{private_minutes:12,compute_used_usd:null,compute_included_usd:18});
  }
  const duplicate=await harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:[line(),
    sandbox('sandbox_linux','vCPUSeconds',.003),sandbox('Sandboxes for GitHub Copilot: Linux','vCPUSeconds',.003)]}:d).read();
  assert.deepEqual(duplicate.actions,{private_minutes:12,compute_used_usd:null,compute_included_usd:18});
});
test('partial compute evidence retries in five minutes; numeric allowance and successful other sources retain one hour',async()=>{
  let unknown=true;
  const h=harness((u,d)=>u.pathname.endsWith('/usage')?{usageItems:unknown?[line(),{...line(),product:'undocumented'}]:[line()]}:d);
  assert.deepEqual((await h.read()).actions,{private_minutes:12,compute_used_usd:null,compute_included_usd:18});
  const n=h.calls.length;unknown=false;h.time(ms+299000);await h.read();assert.equal(h.calls.length,n);
  h.time(ms+300000);assert.deepEqual((await h.read()).actions,{private_minutes:12,compute_used_usd:.072,compute_included_usd:18});
  assert.equal(h.calls.length,n+2);
  assert([...h.vals.keys()].every(k=>k.includes('/services-v3/')));
});
