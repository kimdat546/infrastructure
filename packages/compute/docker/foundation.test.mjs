import { test } from 'node:test';
import { listDockerSandboxes } from './client.mjs';
import { estimateCompute,planCompute,assessLifecycle } from './guards.mjs';
async function checks(){
 const passed=[];const assert=(v,n)=>{if(!v)throw Error("FAIL "+n);passed.push(n)};
 const pat="fake-pat",bearer="fake-bearer",opts={username:"demo",pat,approvedReadOnly:true};
 async function run(responses,options=opts){const calls=[];const report=await listDockerSandboxes(options,{signalFactory:()=>undefined,fetcher:async(url,init)=>{calls.push({url,init});const r=responses.shift();if(!r||r.throw)throw Error(pat);return {ok:r.status===200,status:r.status,json:async()=>r.body}}});return {calls,report}}
 const ok=await run([{status:200,body:{access_token:bearer}},{status:200,body:{sandboxes:[{id:"test",secret:pat}]}}]);
 assert(ok.calls.length===2&&ok.calls[0].url==="https://hub.docker.com/v2/auth/token"&&ok.calls[0].init.method==="POST"&&JSON.parse(ok.calls[0].init.body).secret===pat,"fixed auth host and payload");
 assert(ok.calls[1].url==="https://public-api.docker.com/v0/sandboxes"&&ok.calls[1].init.method==="GET"&&ok.calls[1].init.headers.Authorization==="Bearer "+bearer&&ok.calls.every(c=>c.init.redirect==="error"),"only metadata GET; no redirects");
 assert(ok.report.inventory.returned_count===1&&!ok.report.inventory.complete&&ok.report.inventory.active_count===null,"list not complete");
 assert(!JSON.stringify(ok.report).includes(pat)&&!JSON.stringify(ok.report).includes(bearer),"credentials omitted");
 assert((await run([],{...opts,approvedReadOnly:false})).calls.length===0,"approval before network");
 assert((await run([{status:403}])).calls.length===1,"auth denied stops");
 assert((await run([{status:200,body:{}}])).calls.length===1,"missing bearer stops");
 const rate=await run([{status:200,body:{access_token:bearer}},{status:429}]);assert(rate.calls.length===2&&rate.report.http_status===429,"no retries");
 assert((await run([{status:200,body:{access_token:bearer}},{status:200,body:{unexpected:[]}}])).report.inventory===null,"unrecognized shape not zero");
 assert(!JSON.stringify((await run([{throw:true}])).report).includes(pat),"network error sanitized");
 assert(estimateCompute({size:"micro",seconds:3600}).estimated_compute_usd===.07,"micro estimate");
 assert(estimateCompute({size:"small",seconds:1800}).estimated_compute_usd===.070002,"small rounded estimate");
 let bad=0;for(const x of [{size:"bad",seconds:1},{size:"small",seconds:0},{size:"small",seconds:Infinity}]){try{estimateCompute(x)}catch{bad++}}assert(bad===3,"invalid estimates");
 const now=new Date("2026-12-17T09:00:00Z"),credit={eligible:true,currency:"USD",available_usd:10,observed_at:"2026-12-17T08:59:00Z",expires_at:"2027-01-01T00:00:00Z"};
 const p=planCompute({now,credit,policy:{enabled:false}});assert(!p.launch_allowed&&p.estimate.estimated_compute_usd===.140004,"full TTL cost and locked execution");
 assert(planCompute({now,credit:null,policy:{enabled:false}}).reasons.includes("credit_unverified_stale_or_insufficient"),"unknown credit");
 assert(planCompute({now,credit:{...credit,observed_at:"2026-12-16T00:00:00Z"},policy:{enabled:false}}).reasons.includes("credit_unverified_stale_or_insufficient"),"stale credit");
 assert(planCompute({now,credit,size:"large",policy:{enabled:false}}).reasons.includes("exceeds_proposed_half_dollar_cap"),"large exceeds cap");
 assert(planCompute({now,credit,providerTtlMinutes:30,policy:{enabled:false}}).reasons.includes("ttl_requires_60_minutes_and_cleanup_margin"),"TTL check");
 assert(!planCompute({now,credit,policy:{enabled:true}}).launch_allowed,"policy toggle cannot enable");
 assert(assessLifecycle({ownedId:"a",observedId:"b",state:"absent",confirmedAbsent:true}).action==="manual_reconcile_identity","wrong identity");
 assert(assessLifecycle({ownedId:"a",observedId:"a",createOutcome:"uncertain"}).action==="reconcile_no_create_retry","no duplicate creation");
 assert(!assessLifecycle({ownedId:"a",observedId:"a",state:"stopped"}).cleanup_verified,"stop not deletion");
 assert(!assessLifecycle({ownedId:"a",observedId:"a",state:"running",providerTtlVerified:true,deadlinePassed:true}).cleanup_verified,"timeout not cleanup");
 assert(assessLifecycle({ownedId:"a",observedId:"a",state:"absent",confirmedAbsent:true}).cleanup_verified,"verified absence");
 return passed;
}
test("Docker foundation mock checks",async()=>console.log((await checks()).join("\n")));
