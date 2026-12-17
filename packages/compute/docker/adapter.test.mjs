import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,rmSync,writeFileSync,readFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import {store,recover} from './journal.mjs';
import {inspectContract,prepareRequest,sendLive,ownership} from './adapter.mjs';
globalThis.fetch=()=>{throw Error('offline_network_denied')};
const name='infra-probe-0123456789abcdef',account='mock-account';
const rows=['mono-reset-log','mono-settings-parity','web-box'].map((name,i)=>({name,id:'old-'+i,account}));
const now=Date.parse('2026-12-17T12:30:00Z');
const current={id:'new-1',name,account,status:'running',deadline:now+3600000};
function fixture(t){const dir=mkdtempSync(join(tmpdir(),'infra-journal-'));t.after(()=>rmSync(dir,{recursive:true,force:true}));return {dir,s:store(dir)}}
function start(l){return l.start({jobName:name,account,rows,complete:true})}
function receipt(l,r,extra={}){return l.receipt({requestKey:r.requestKey,account,resourceId:current.id,displayName:name,ttlVerified:true,deadline:current.deadline,observedAt:now,...extra})}
test('contract inspection never asserts wire verification; live transport hard locked',()=>{
 const d=inspectContract({openapi:'3.0.3',paths:{'/v0/sandboxes':{post:{requestBody:{},responses:{202:{}}}}}});assert.equal(d.operations.create.present,true);assert.equal(d.operations.exec.present,false);assert.equal(d.wireSchemaVerified,false);assert.throws(()=>sendLive({enabled:true}),/disabled/);assert.throws(()=>prepareRequest('resume'));
});
test('durable request before receipt; exact ownership, fixed route and no wire data',t=>{
 const {dir,s}=fixture(t),l=s.acquire(),r=start(l);assert.equal(store(dir).read().requestKey,r.requestKey);assert.equal(prepareRequest('create',{record:r}).wireBody,null);assert.throws(()=>l.receipt({requestKey:'wrong',account,resourceId:'new-1'}));const owned=receipt(l,r);assert.equal(ownership(owned,current),true);assert.throws(()=>prepareRequest('exec',{record:owned,row:current}));assert.throws(()=>l.exec({row:current,now:now+300000}));const pending=l.exec({row:current,now});assert.equal(store(dir).read().state,'exec_pending');assert.throws(()=>l.exec({row:current,now}));assert.equal(prepareRequest('exec',{record:pending,row:current}).url,'https://public-api.docker.com/v0/sandboxes/new-1/exec');assert.throws(()=>prepareRequest('exec',{record:pending,row:{...current,status:'paused'}}));for(const row of rows)assert.throws(()=>prepareRequest('remove',{record:owned,row}));l.release();
});
test('exclusive lock across independent process; crash lock never stolen',t=>{
 const {dir,s}=fixture(t),l=s.acquire();const u=new URL('./journal.mjs',import.meta.url).href;const c=spawnSync(process.execPath,['--input-type=module','-e',`import {store} from ${JSON.stringify(u)};try{store(process.argv[1]).acquire();process.exit(9)}catch(e){if(e.message!=='exclusive_lock_held')process.exit(8)}`,dir]);assert.equal(c.status,0);l.release();const dead=spawnSync(process.execPath,['--input-type=module','-e',`import {store} from ${JSON.stringify(u)};store(process.argv[1]).acquire();`,dir]);assert.equal(dead.status,0);assert.throws(()=>s.acquire(),/held/);
});
test('ambiguous create blocks retry and cannot adopt a resource by name',t=>{
 const {s}=fixture(t),l=s.acquire();const r=start(l);l.release();const l2=s.acquire();assert.throws(()=>start(l2),/unresolved/);assert.equal(recover(r,{account,rows:[...rows,current],complete:true}).action,'manual_reconcile_no_retry');assert.throws(()=>l2.close({account,rows,complete:true}));l2.release();
});
test('bad TTL retains returned ID, but cannot execute; protected IDs never bound',t=>{
 const {s}=fixture(t),l=s.acquire(),r=start(l);const x=receipt(l,r,{ttlVerified:false});assert.equal(x.resourceId,current.id);assert.equal(x.state,'reconcile');assert.throws(()=>prepareRequest('exec',{record:x,row:current}));assert.equal(recover(x,{account,rows:[...rows,current],complete:true}).action,'review_owned_cleanup');l.release();const f=fixture(t),q=f.s.acquire(),z=start(q);assert.equal(receipt(q,z,{resourceId:'old-0'}).receiptBound,false);q.release();
});
test('cleanup requires independent complete absence; deletion intent is not closure',t=>{
 const {s}=fixture(t),l=s.acquire(),r=start(l);receipt(l,r);const x=l.cleanup();assert.equal(prepareRequest('remove',{record:x,row:current}).method,'DELETE');assert.equal(recover(x,{account,rows,complete:true}).blockNewJobs,true);assert.throws(()=>l.close({account,rows,complete:false}));assert.throws(()=>l.close({account,rows:[...rows,current],complete:true}));assert.throws(()=>l.close({account:'other',rows,complete:true}));assert.equal(l.close({account,rows,complete:true}).cleanupVerified,true);l.release();
});
test('corruption and interrupted write fail closed',t=>{
 const {dir,s}=fixture(t),l=s.acquire();start(l);const p=join(dir,'journal.json');const d=JSON.parse(readFileSync(p,'utf8'));d.record.state='closed';writeFileSync(p,JSON.stringify(d));assert.throws(()=>s.read(),/corrupt/);assert.throws(()=>start(l));l.release();const f=fixture(t);writeFileSync(join(f.dir,'journal.tmp-crash'),'partial',{mode:0o600});assert.throws(()=>f.s.read(),/incomplete/);
});
