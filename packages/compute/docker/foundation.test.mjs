import { test } from 'node:test';
import { estimateCompute,planCompute,assessLifecycle } from './guards.mjs';
async function checks(){
 const passed=[];const assert=(v,n)=>{if(!v)throw Error("FAIL "+n);passed.push(n)};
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
test("Remaining legacy Docker guard checks",async()=>console.log((await checks()).join("\n")));
