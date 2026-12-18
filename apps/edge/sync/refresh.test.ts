import {spawnSync} from 'node:child_process';
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {collectCloud,refresh,appendVerified,syncOnce} from './refresh.ts';

const t=21000*86400+600;
const database='12345678-abcd-abcd-abcd-123456789abc';
const record={inventory:[t,...Array(24).fill(0)],days:Array.from({length:30},(_,i)=>[t-600-(30-i)*86400,1,0,0])};
const fixture=()=>{
  let writes=0;
  const host={
    owner:'owner',team:'team',
    call:async(name:string,args:Record<string,unknown>)=>{
      if(name.startsWith('github_')) return {repositories:Array.from({length:args.page_offset?1:100},(_,i)=>({
        id:String(Number(args.page_offset)*100+i+1),name:i===0&&!args.page_offset?'infrastructure':'other',
        owner:{login:'owner'},archived:i===2,visibility:i%2?'private':'public'}))};
      if(name==='vercel_list_projects')return {result:{projects:[{id:'p',accountId:'team',name:'app'}]}};
      if(name==='vercel_list_deployments')return {result:{deployments:{deployments:[{name:'app',state:'ERROR',target:'production'}]}}};
      throw Error('costs_not_found');
    },
    cloud:async()=>({counts:[2,1,1,0,3,1,0,0,0,-1],traffic:[9,0,1,2,0,1],rows:Array(30).fill({})}),
    validate:async({inventory}:{inventory:number[]})=>({inventory,days:record.days}),
    append:async()=>{writes++;return {inserted:true,matched:true};}
  };
  return {host,writes:()=>writes};
};
test('read-only by default, all pages, explicit missing costs',async ctx=>{
  ctx.mock.method(Date,'now',()=>t*1000);
  const {host,writes}=fixture();
  const validate=async({inventory}:{inventory:number[]})=>{
    assert.deepEqual(inventory,[t,2,1,1,0,3,1,0,51,50,1,1,0,1,0,0,0,-1,0,9,0,1,2,0,1]);
    return {inventory,days:record.days};
  };
  assert.equal((await refresh({...host,validate,append:undefined})).status,'validated');
  assert.equal(writes(),0);
  assert.equal((await refresh({...host,validate})).status,'verified');
  assert.equal(writes(),1);
});
test('duplicate page, scope mismatch, incomplete history and failed preflight block writes',async ctx=>{
  ctx.mock.method(Date,'now',()=>t*1000);
  const {host,writes}=fixture();
  for(const change of [
    {owner:'different'},{team:'different'},
    {call:(name:string,args:object)=>host.call(name,{...args,page_offset:0})},
    {cloud:async()=>({...await host.cloud(),rows:[]})},
    {validate:async()=>{throw Error('preflight');}},
    {validate:async()=>record}
  ])await assert.rejects(refresh({...host,...change}));
  assert.equal(writes(),0);
});
test('rollover stops writes and ambiguous acknowledgement stops retries',async ctx=>{
  const {host,writes}=fixture();
  let now=t;
  ctx.mock.method(Date,'now',()=>now*1000);
  await assert.rejects(refresh({...host,append:async()=>{await host.append();return {inserted:true,matched:false};}}));
  assert.equal(writes(),1);
  now=t-600+86399;
  await assert.rejects(refresh({...host,validate:async x=>{now++;return host.validate(x);}}));
  assert.equal(writes(),1);
});
test('cloud rejects other accounts and incomplete pagination',async()=>{
  const queries={today:'today',history:'history'};
  for(const info of [{total_pages:2},{cursor:'next'},{total_count:2},{next_page:true}]){
    await assert.rejects(collectCloud(async()=>({success:true,result:[{id:'infra-dashboard'}],result_info:info}),'a',t,queries),/Incomplete/);
  }
  await assert.rejects(collectCloud(async()=>({success:true,result:[{id:'other'}]}),'a',t,queries),/scope/);
});
test('D1 requires matching identity, bound insert and exact read-back',async ctx=>{
  ctx.mock.method(Date,'now',()=>t*1000);
  let writes=0;
  const request=async({path,body}:{path:string;body?:any})=>{
    if(path.endsWith('settings'))return {success:true,result:{bindings:[{name:'HISTORY',id:database,type:'d1'}]}};
    if(path.endsWith('query')){
      const expected=readFileSync('apps/edge/append.sql','utf8').replace(/\s+/g,' ').trim();
      if(body.sql.startsWith('INSERT')){
        assert.equal(body.sql,expected);
        assert.deepEqual(body.params,[String(t),JSON.stringify(record.inventory),JSON.stringify(record.days)]);
        writes++;
        return {success:true,result:[{success:true,meta:{changes:1}}]};
      }
      return {success:true,result:[{success:true,results:[{observed:t,inventory:JSON.stringify(record.inventory),days:'[]'}]}]};
    }
    return {success:true,result:{uuid:database,name:'infra-dashboard-history'}};
  };
  await assert.rejects(appendVerified(request,'a','0'.repeat(36),record));
  assert.equal(writes,0);
  assert.deepEqual(await appendVerified(request,'a',database,record),{inserted:true,matched:false});
  assert.equal(writes,1);
});

test('local Wasm checker loads under native Node and rejects invalid input',()=>{
  const checked=spawnSync(process.execPath,['apps/edge/check-inventory.ts'],{
    input:'{',encoding:'utf8'
  });
  assert.equal(checked.status,1);
  assert.equal(checked.stdout,'');
  assert.equal(checked.stderr.trim(),'Inventory rejected. Keep the last verified version.');
});

test('adapter publishes only after Rust and Wasm validation',()=>{
  const now=Math.floor(Date.now()/1000);
  const stamp=now%86400<60?now-60:now;
  const inventory=[stamp,...Array(24).fill(0)];
  const rows=Array.from({length:30},(_,i)=>({
    dimensions:{date:new Date((stamp-(30-i)*86400)*1000).toISOString().slice(0,10)},
    sum:{requests:50,errors:0,subrequests:14}
  }));
  const run=()=>spawnSync(process.execPath,['apps/edge/sync/validate.ts'],{
    input:JSON.stringify({inventory,rows}),encoding:'utf8'
  });
  const valid=run();
  assert.equal(valid.status,0);
  assert.equal(JSON.parse(valid.stdout).days.length,30);
  rows[1]=rows[0];
  const invalid=run();
  assert.equal(invalid.status,1);
  assert.equal(invalid.stdout,'');
});

test('host invokes a fixed collector with serialized data and defaults to no write',async ctx=>{
  ctx.mock.method(Date,'now',()=>t*1000);
  const {host}=fixture();
  const code:string[]=[];
  const receipt=await syncOnce({...host,queries:{today:'today',history:'history'},
    execute:async source=>{code.push(source);return host.cloud();}});
  assert.equal(code.length,1);
  assert.match(code[0],/collectCloud/);
  assert.doesNotMatch(code[0],/INSERT INTO/);
  assert.equal(receipt.status,'validated');
});
