import {test} from 'node:test';
import assert from 'node:assert/strict';
import {estimate,preflight,createIntent,execIntent,cleanupIntent,begin,transition,detectOrphans,executeLive} from './lifecycle.mjs';
globalThis.fetch=()=>{throw Error('offline_network_denied')};
const now=Date.parse('2026-12-17T12:30:00Z');
const job={name:'infra-probe-0123456789abcdef',size:'micro',workSeconds:300,ttlSeconds:3600,onTimeout:'delete',task:'smoke_echo'};
const old=['mono-reset-log','mono-settings-parity','web-box'].map((name,i)=>({id:'old-'+i,name}));
const row={id:'new-1',name:job.name,account:'mock-account',status:'running',onTimeout:'delete',deadline:now+3600000};
const init=()=>begin(job,{account:row.account,rows:old,complete:true});
const creating=()=>transition(init(),{type:'create_requested'});
const running=()=>transition(creating(),{type:'created',row,now});
const cleanup=()=>transition(running(),{type:'cancel'});
test('rates, fixed limits and locked live transport',()=>{
 assert.equal(estimate('micro',3600),.069984);assert.equal(estimate('micro',300),.005832);assert.equal(estimate('xl',3600),1.119996);assert.throws(()=>estimate('bad',1));assert.throws(()=>estimate('micro',0));
 const evidence=Object.fromEntries(['accountIdentity','tariff','ttlDelete','noPaidOverage','completeInventory','exclusiveLease','durableJournal','restrictedNetwork','approvedExactJob','schemaVerified'].map(k=>[k,true]));Object.assign(evidence,{activeJobs:0,unresolvedJobs:0});
 const credit={observedAt:new Date(now).toISOString(),expiresAt:'2027-05-01T00:00:00Z',eligible:true,currency:'USD',available:185.35};
 const p=preflight({job,credit,evidence,now});assert.equal(p.readyForSimulation,true);assert.equal(p.liveAllowed,false);assert.throws(executeLive,/disabled/);
 assert.equal(preflight({job,credit:{...credit,available:0},evidence,now}).readyForSimulation,false);assert.equal(preflight({job,credit,evidence,now:now+3600001}).readyForSimulation,false);assert.equal(preflight({job,credit:{...credit,expiresAt:new Date(now+1000).toISOString()},evidence,now}).readyForSimulation,false);assert.equal(preflight({job,credit,evidence:{...evidence,activeJobs:1},now}).readyForSimulation,false);assert.equal(preflight({job,credit,evidence:{...evidence,noPaidOverage:false},now}).readyForSimulation,false);assert.equal(preflight({job:{...job,size:'large'},credit,evidence,now}).readyForSimulation,false);
});
test('creator is a semantic intent, no wire body and no reuse',()=>{
 const c=createIntent(job);assert.equal(c.method,'POST');assert.equal(c.url,'https://public-api.docker.com/v0/sandboxes');assert.equal(c.wireBody,null);assert.equal(c.semantic.onTimeout,'delete');assert.deepEqual(c.semantic.credentials,[]);assert.throws(()=>createIntent({...job,name:'web-box'}));assert.throws(()=>createIntent({...job,onTimeout:'stop'}));assert.throws(()=>begin(job,{account:row.account,rows:[...old,{id:'other',name:job.name}],complete:true}));assert.throws(()=>begin(job,{account:row.account,rows:old,complete:false}));assert.throws(()=>transition(creating(),{type:'created',row:{...row,id:'old-0'},now}));assert.throws(()=>transition(creating(),{type:'created',row:{...row,onTimeout:'stop'},now}));
});
test('executor fixed argv and exact ownership, deadline checks',()=>{
 const j=running();const e=execIntent(j,row,now);assert.deepEqual(e.semantic.argv,['echo','infra-smoke-ok']);assert.equal(e.semantic.timeoutSeconds,300);assert.equal(e.wireBody,null);assert.throws(()=>execIntent(j,{...row,id:'old-0'},now));assert.throws(()=>execIntent(j,{...row,name:'web-box'},now));assert.throws(()=>execIntent(j,{...row,account:'other'},now));assert.throws(()=>execIntent(j,{...row,status:'paused'},now));assert.throws(()=>execIntent(j,row,now+300000));assert.throws(()=>execIntent(j,{...row,deadline:row.deadline+1000},now));assert.equal(transition(j,{type:'exec_requested',row,now}).state,'executing');
});
test('cleanup never assumes delete response is absence',()=>{
 const j=cleanup();assert.equal(cleanupIntent(j,row).method,'DELETE');assert.throws(()=>cleanupIntent(j,{...row,id:'old-1'}));assert.throws(()=>cleanupIntent(j,{...row,name:'mono-settings-parity'}));assert.equal(transition(j,{type:'delete_accepted'}).cleanupVerified,false);const u=transition(j,{type:'delete_uncertain'});assert.equal(u.state,'needs_reconcile');assert.throws(()=>transition(u,{type:'create_requested'}));assert.throws(()=>transition(u,{type:'absence_verified',account:row.account,id:row.id,complete:false,absent:true}));assert.throws(()=>transition(u,{type:'absence_verified',account:'other',id:row.id,complete:true,absent:true}));assert.equal(transition(u,{type:'absence_verified',account:row.account,id:row.id,complete:true,absent:true}).cleanupVerified,true);const c=transition(creating(),{type:'create_uncertain'});assert.throws(()=>transition(c,{type:'create_requested'}));assert.throws(()=>cleanupIntent(c,row));
});
test('orphan detection is report-only and fails closed on incomplete inventory',()=>{
 assert.equal(detectOrphans([],old,{complete:true,account:row.account}).blockNewJobs,false);assert.equal(detectOrphans([],old,{complete:false,account:row.account}).blockNewJobs,true);const r=detectOrphans([running()],[...old,row],{complete:true,account:row.account});assert.equal(r.blockNewJobs,true);assert.equal(r.automaticDeletion,false);assert.equal(detectOrphans([],[...old,row],{complete:true,account:row.account}).candidates[0].reason,'unowned_prefix_match_manual_review');
});
