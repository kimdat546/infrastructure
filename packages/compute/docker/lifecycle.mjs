// Phase 3B: simulation only. No network, credentials or live transport.
const PROTECTED=Object.freeze(['mono-reset-log','mono-settings-parity','web-box']);
const RATE=Object.freeze({micro:1944,small:3889,medium:7778,large:15556,xl:31111}); // units of 1e-8 USD/sec, console snapshot
const BASE='https://public-api.docker.com/v0/sandboxes';
const validId=v=>typeof v==='string'&&/^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$/.test(v);
const validName=v=>typeof v==='string'&&/^infra-probe-[a-f0-9]{16}$/.test(v);
const protectedName=v=>typeof v==='string'&&PROTECTED.includes(v.toLowerCase());
function estimate(size,seconds){
 if(!Object.hasOwn(RATE,size)||!Number.isSafeInteger(seconds)||seconds<1||seconds>86400)throw Error('invalid_estimate');
 return Math.ceil(RATE[size]*seconds/100)/1e6;
}
function preflight({job={},credit={},evidence={},now=Date.now()}={}){
 const reasons=[];let reserve=null;
 if(!validName(job.name)||protectedName(job.name)||job.size!=='micro'||job.workSeconds!==300||job.ttlSeconds!==3600||job.onTimeout!=='delete'||job.task!=='smoke_echo')reasons.push('job_not_allowed');
 try{reserve=estimate(job.size,job.ttlSeconds)}catch{reasons.push('estimate_invalid')}
 if(reserve===null||reserve>0.07)reasons.push('reserve_exceeds_cap');
 const observed=Date.parse(credit.observedAt),expires=Date.parse(credit.expiresAt);
 if(!Number.isFinite(now)||!Number.isFinite(observed)||now<observed||now-observed>3600000||!Number.isFinite(expires)||expires<=now+86400000||credit.eligible!==true||credit.currency!=='USD'||!Number.isFinite(credit.available)||credit.available<1||reserve===null||credit.available<reserve)reasons.push('credit_not_verified');
 for(const k of ['accountIdentity','tariff','ttlDelete','noPaidOverage','completeInventory','exclusiveLease','durableJournal','restrictedNetwork','approvedExactJob','schemaVerified'])if(evidence[k]!==true)reasons.push(k+'_unverified');
 if(evidence.activeJobs!==0||evidence.unresolvedJobs!==0)reasons.push('concurrency_or_orphan_block');
 return {readyForSimulation:reasons.length===0,liveAllowed:false,reservedComputeUsd:reserve,reasons:[...reasons,'live_transport_disabled']};
}
function createIntent(job){
 if(!validName(job?.name)||job.size!=='micro'||job.ttlSeconds!==3600||job.onTimeout!=='delete'||job.workSeconds!==300||job.task!=='smoke_echo')throw Error('invalid_create_intent');
 return {method:'POST',url:BASE,semantic:{name:job.name,kit:'shell',size:'micro',ttlSeconds:3600,onTimeout:'delete',network:'deny_all',credentials:[],mounts:[],ports:[]},wireBody:null,liveAllowed:false};
}
function assertOwned(j,row){
 if(!j||!row||!validId(j.id)||row.id!==j.id||!validName(j.name)||row.name!==j.name||protectedName(row.name)||j.preexistingIds.includes(row.id)||j.preexistingNames.includes(row.name)||j.account!==row.account||j.createdByThisJob!==true)throw Error('ownership_unverified');
}
function execIntent(j,row,now){
 assertOwned(j,row);
 if(j.state!=='running'||row.status!=='running'||row.onTimeout!=='delete'||!Number.isFinite(row.deadline)||row.deadline!==j.deadline||!Number.isFinite(now)||now<j.createdAt||now+300000>j.deadline||now>=j.workDeadline)throw Error('execution_gate');
 return {method:'POST',url:BASE+'/'+encodeURIComponent(j.id)+'/exec',semantic:{argv:['echo','infra-smoke-ok'],timeoutSeconds:Math.min(300,Math.floor((j.workDeadline-now)/1000))},wireBody:null,liveAllowed:false};
}
function cleanupIntent(j,row){
 assertOwned(j,row);
 if(!['running','executing','cleanup_pending','needs_reconcile'].includes(j.state))throw Error('cleanup_gate');
 return {method:'DELETE',url:BASE+'/'+encodeURIComponent(j.id),wireBody:null,liveAllowed:false};
}
function begin(job,{account,rows,complete}={}){
 if(!validName(job?.name)||typeof account!=='string'||!account||complete!==true||!Array.isArray(rows)||rows.some(r=>!validId(r.id)||typeof r.name!=='string'||r.name===job.name)||new Set(rows.map(r=>r.id)).size!==rows.length)throw Error('baseline_unverified');
 return {name:job.name,account,state:'planned',id:null,createdByThisJob:false,preexistingIds:rows.map(r=>r.id),preexistingNames:rows.map(r=>r.name),deadline:null,createdAt:null,workDeadline:null,cleanupVerified:false};
}
function transition(j,event){
 const e=event??{};const next={...j};
 if(j.state==='planned'&&e.type==='create_requested'){next.state='creating';return next}
 if(j.state==='creating'&&e.type==='create_uncertain'){next.state='needs_reconcile';return next}
 if(j.state==='creating'&&e.type==='created'){
  const r=e.row;if(!r||!validId(r.id)||r.name!==j.name||r.account!==j.account||j.preexistingIds.includes(r.id)||j.preexistingNames.includes(r.name)||protectedName(r.name)||!Number.isFinite(e.now)||r.status!=='running'||r.onTimeout!=='delete'||!Number.isFinite(r.deadline)||r.deadline<=e.now||r.deadline>e.now+3600000)throw Error('create_evidence_invalid');
  return {...next,id:r.id,createdByThisJob:true,createdAt:e.now,deadline:r.deadline,workDeadline:Math.min(e.now+300000,r.deadline),state:'running'};
 }
 if(j.state==='running'&&e.type==='exec_requested'){execIntent(j,e.row,e.now);next.state='executing';return next}
 if(['running','executing'].includes(j.state)&&['exec_finished','exec_failed','deadline','cancel'].includes(e.type)){next.state='cleanup_pending';return next}
 if(j.state==='cleanup_pending'&&e.type==='delete_accepted'){next.state='cleanup_pending';return next}
 if(j.state==='cleanup_pending'&&e.type==='delete_uncertain'){next.state='needs_reconcile';return next}
 if(['cleanup_pending','needs_reconcile'].includes(j.state)&&e.type==='absence_verified'&&j.createdByThisJob&&e.account===j.account&&e.id===j.id&&e.complete===true&&e.absent===true){next.state='closed';next.cleanupVerified=true;return next}
 throw Error('invalid_transition');
}
function detectOrphans(jobs,rows,{complete=false,account}={}){
 if(!Array.isArray(jobs)||!Array.isArray(rows)||complete!==true||!account)return {status:'unknown',blockNewJobs:true,candidates:[]};
 const candidates=jobs.filter(j=>j.account===account&&j.state!=='closed').map(j=>({name:j.name,reason:j.id&&rows.some(r=>r.id===j.id)?'owned_id_still_visible':'unresolved_journal'}));
 for(const r of rows)if(validName(r.name)&&!jobs.some(j=>j.id===r.id&&j.name===r.name&&j.account===account))candidates.push({name:r.name,reason:'unowned_prefix_match_manual_review'});
 return {status:candidates.length?'review':'clear',blockNewJobs:candidates.length>0,candidates,automaticDeletion:false};
}
function executeLive(){throw Error('phase_3b_live_transport_disabled')}
export {PROTECTED,estimate,preflight,createIntent,execIntent,cleanupIntent,begin,transition,detectOrphans,executeLive};
