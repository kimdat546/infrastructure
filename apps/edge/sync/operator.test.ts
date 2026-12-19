import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {gzipSync} from 'node:zlib';
import {spawnSync} from 'node:child_process';
import {DatabaseSync} from 'node:sqlite';
import {trialSlot,readRelease,operate,releasePart,readUsage} from './operator.ts';
import {syncOnce,appendVerified} from './refresh.ts';

const t=21000*86400+3600;
const dbId='12345678-abcd-abcd-abcd-123456789abc';
const record={
  inventory:[t,...Array(24).fill(0)],
  days:Array.from({length:30},(_,i)=>[t-3600-(30-i)*86400,10,1,5])
};

test('a seven-day trial permits only the approved hourly windows',()=>{
  for(const h of [12,24]){
    const slots=new Set();
    for(let hour=0;hour<168;hour++){
      const now=t+hour*3600;
      if(hour%h) assert.throws(()=>trialSlot(t,h,now));
      else {
        const s=trialSlot(t,h,now+3599);
        assert.equal(s.start,now);
        assert.equal(s.end,now+3600);
        slots.add(s.start);
      }
    }
    assert.equal(slots.size,168/h);
    for(const now of [t-1,t+168*3600])assert.throws(()=>trialSlot(t,h,now));
  }
  for(const h of [0,1,6,13,48])assert.throws(()=>trialSlot(t,h,t));
});
test('out-of-window run contacts no service',async ctx=>{
  ctx.mock.method(Date,'now',()=>t*1000);
  let calls=0;
  await assert.rejects(operate({trial:{start:t+3600,intervalHours:24},
    execute:async()=>{calls++;return {};}} as any,syncOnce),/inactive/);
  assert.equal(calls,0);
});
test('mixed versions and damaged release parts cannot reach the preflight',async()=>{
  let index=0;
  await assert.rejects(readRelease(async()=>({index,parts:2,chunk:'abcd',version:String(++index)}),dbId));
  for(const chunk of [null,'','abc\n!', 'A'.repeat(20000)]){
    await assert.rejects(readRelease(async()=>({index:0,parts:1,version:'v',chunk}),dbId));
  }
});
test('atomic D1 condition prevents a second write in the same slot',async ctx=>{
  let stamp=t;
  ctx.mock.method(Date,'now',()=>stamp*1000);
  const db=new DatabaseSync(':memory:');
  db.exec(readFileSync('apps/edge/history.sql','utf8'));
  const request=async({path,body}:any)=>{
    if(path.endsWith('settings'))return {success:true,result:{bindings:[{name:'HISTORY',id:dbId,type:'d1'}]}};
    if(!path.endsWith('query'))return {success:true,result:{uuid:dbId,name:'infra-dashboard-history'}};
    const sql=db.prepare(body.sql);
    const params=Object.fromEntries(body.params.map((v:string,i:number)=>['?'+(i+1),v]));
    const result=body.sql.startsWith('INSERT')?{meta:sql.run(params)}:{results:sql.all()};
    return {success:true,result:[{success:true,...result}]};
  };
  const append=()=>appendVerified(request,'a',dbId,{...record,
    inventory:[stamp,...record.inventory.slice(1)]},{start:t,end:t+3600});
  try{
    assert.deepEqual(await append(),{inserted:true,matched:true});
    stamp++;
    assert.deepEqual(await append(),{inserted:false,matched:false});
    stamp=t+3600;
    await assert.rejects(append());
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM observations').get()?.n,1);
  }finally{db.close();}
});
test('wrong module hash emits no record, even with well-formed gzip',()=>{
  const bad=spawnSync(process.execPath,['apps/edge/sync/portable.ts'],{encoding:'utf8',
    input:JSON.stringify({compressed:gzipSync('example').toString('base64'),sample:record})});
  assert.equal(bad.status,1);
  assert.equal(bad.stdout,'');
});
const accessRequest=(o:{allowed?:unknown;idps?:unknown[];subdomain?:boolean;session?:unknown}={})=>async({path}:any)=>{
  // An explicit undefined allowed_idps must stay undefined, not fall back to the default.
  const allowed='allowed' in o?o.allowed:['otp'],idps=o.idps??[{type:'onetimepin',id:'otp'}],subdomain=o.subdomain??false;
  if(path.endsWith('/deployments'))return {result:{deployments:[{versions:[{percentage:100}]}]}};
  if(path.endsWith('/settings'))return {result:{bindings:[{name:'HISTORY',id:dbId,type:'d1'}]}};
  if(path.endsWith('/apps'))return {result:[{domain:'infra.hypercoding.dev',type:'self_hosted',allowed_idps:allowed,
    destinations:[{uri:'infra.hypercoding.dev'}],session_duration:'session' in o?o.session:'15m',http_only_cookie_attribute:true,
    policies:[{decision:'allow',include:[{email:{email:'owner@example.test'}}]}]}]};
  if(path.endsWith('/domains'))return {result:[{hostname:'infra.hypercoding.dev',service:'infra-dashboard',enabled:true}]};
  if(path.endsWith('/identity_providers'))return {result:idps};
  if(path.endsWith('/subdomain'))return {result:{enabled:subdomain}};
  // Reaching the module download means every Access check passed.
  throw Error('Unexpected download');
};
const otp={type:'onetimepin',id:'otp'},github={type:'github',id:'gh'};
test('a public alternate route stops the run before downloading modules',async()=>{
  await assert.rejects(releasePart(accessRequest({subdomain:true}),'account',dbId,0),/access configuration changed/);
});
test('Access allows OTP, GitHub or both as login methods',async()=>{
  for(const allowed of [['otp'],['gh'],['otp','gh'],['gh','otp']])
    await assert.rejects(releasePart(accessRequest({allowed,idps:[otp,github]}),'account',dbId,0),/Unexpected download/);
  await assert.rejects(releasePart(accessRequest({allowed:['gh'],idps:[github]}),'account',dbId,0),/Unexpected download/);
});
test('Access session duration is 15 minutes or 7 days, nothing else',async()=>{
  for(const session of ['15m','168h'])
    await assert.rejects(releasePart(accessRequest({session}),'account',dbId,0),/Unexpected download/);
  for(const session of ['24h','169h','720h','7d','',undefined,168])
    await assert.rejects(releasePart(accessRequest({session}),'account',dbId,0),/access configuration changed/);
});
test('Access fails closed on unknown IdP types, all-IdP apps and missing ids',async()=>{
  const google={type:'google',id:'g'};
  for(const [allowed,idps] of [
    [['g'],[otp,github,google]],              // unknown type
    [['otp','g'],[otp,google]],               // allowlisted plus unknown type
    [[],[otp,github]],                        // empty list allows every IdP
    [undefined,[otp,github]],
    [['missing'],[otp,github]],               // id not found
    [['otp','gh'],[otp]],
    [['otp','otp'],[otp]],                    // duplicate id
    [['otp'],[otp,{type:'github',id:'otp'}]], // ambiguous id
    [[{}],[otp]],
  ] as [unknown,unknown[]][])
    await assert.rejects(releasePart(accessRequest({allowed,idps}),'account',dbId,0),/access configuration changed/);
});

test('D1 report checks account, UTC day and nesting, missing groups remain unknown',async()=>{
  const date=new Date(t*1000).toISOString().slice(0,10);
  const group={dimensions:{date},sum:{rowsRead:10,rowsWritten:0,readQueries:1,writeQueries:0}};
  const load=(fields:any)=>readUsage(async()=>({data:{viewer:{accounts:[
    {accountTag:'a',all:[group],history:[],...fields}
  ]}}}),'a',dbId,'query',t);
  assert.deepEqual(await load({}),{day:date,all:{read:10,written:0},history:null});
  assert.deepEqual(await load({all:[]}),{day:date,all:null,history:null});
  for(const fields of [
    {accountTag:'b'},{all:[group,group]},{all:[{...group,dimensions:{date:'2000-01-01'}}]},
    {history:[{...group,sum:{...group.sum,rowsRead:11}}]},
    {all:[{...group,sum:{...group.sum,rowsWritten:-1}}]}
  ])await assert.rejects(load(fields));
});
