// Pure calculations. No mutation or execution authorization.
const RATES=Object.freeze({micro:70000,small:140004,medium:280008,large:560016,xl:1120000});
function estimateCompute({size,seconds}){
 if(!Object.hasOwn(RATES,size)||!Number.isSafeInteger(seconds)||seconds<1||seconds>86400)throw Error("invalid estimate input");
 const micro_usd=Math.ceil(RATES[size]*seconds/3600);
 return {size,seconds,micro_usd,estimated_compute_usd:micro_usd/1000000,rate_source:"owner screenshot rounded hourly estimates; not live",excludes:"tax, storage, inference, other jobs, rate changes"};
}
function planCompute({size="small",workMinutes=30,providerTtlMinutes=60,credit=null,now=new Date(),policy=null}={}){
 const reasons=[];
 if(!policy||policy.enabled!==false)reasons.push("foundation_policy_missing_or_changed");
 if(!["micro","small","medium"].includes(size))reasons.push("large_or_xl_requires_separate_review");
 if(!Number.isInteger(workMinutes)||workMinutes<1||workMinutes>30)reasons.push("invalid_work_window");
 if(providerTtlMinutes!==60||workMinutes>=providerTtlMinutes)reasons.push("ttl_requires_60_minutes_and_cleanup_margin");
 let estimate=null;try{estimate=estimateCompute({size,seconds:providerTtlMinutes*60})}catch{reasons.push("invalid_estimate")}
 if(!estimate||estimate.micro_usd>500000)reasons.push("exceeds_proposed_half_dollar_cap");
 const clock=now instanceof Date?now.getTime():NaN,observed=Date.parse(credit?.observed_at??""),expiry=Date.parse(credit?.expires_at??"");
 const fresh=Number.isFinite(clock)&&Number.isFinite(observed)&&clock>=observed&&clock-observed<=3600000;
 if(!fresh||credit?.eligible!==true||credit?.currency!=="USD"||!Number.isFinite(credit?.available_usd)||!Number.isFinite(expiry)||expiry<=clock+providerTtlMinutes*60000||!estimate||credit.available_usd<estimate.estimated_compute_usd)reasons.push("credit_unverified_stale_or_insufficient");
 reasons.push("foundation_execution_disabled");
 return {launch_allowed:false,estimate,work_minutes:workMinutes,provider_ttl_minutes:providerTtlMinutes,proposed_timeout_action:"delete",reasons};
}
function assessLifecycle({ownedId,observedId,state,createOutcome,providerTtlVerified=false,deadlinePassed=false,confirmedAbsent=false}={}){
 if(typeof ownedId!=="string"||!ownedId||ownedId!==observedId)return {cleanup_verified:false,action:"manual_reconcile_identity"};
 if(createOutcome==="uncertain")return {cleanup_verified:false,action:"reconcile_no_create_retry"};
 if(confirmedAbsent===true&&state==="absent")return {cleanup_verified:true,action:"none"};
 if(state==="stopped")return {cleanup_verified:false,action:"stopped_but_deletion_unverified"};
 if(!providerTtlVerified||deadlinePassed)return {cleanup_verified:false,action:"manual_cleanup_required"};
 return {cleanup_verified:false,action:"observe_no_mutation"};
}
export { estimateCompute, planCompute, assessLifecycle };
