// Offline conservative estimate, never a provider hard stop or execution grant.
const LARGE_RESERVE=570000, FLOOR=10000000, WARN=50000000, CRITICAL=25000000;
const integer=v=>Number.isSafeInteger(v)&&v>=0;
export function assessCredit({snapshotMicrousd,observedAt,expiresAt,now,eligible,accountMatched,ledgerComplete,inventoryComplete,untrackedUsageBoundMicrousd,charges=[],reservations=[]}={}){
 const blocked=reason=>({status:'unknown',reason,remainingMicrousd:null,estimatedAfterNextMicrousd:null,alert:'block',canReserve:false,liveAllowed:false});
 if(![snapshotMicrousd,observedAt,expiresAt,now,untrackedUsageBoundMicrousd].every(integer)||now<observedAt||now-observedAt>3600000||expiresAt-now<=86400000||eligible!==true||accountMatched!==true||ledgerComplete!==true||inventoryComplete!==true)return blocked('evidence_missing_or_stale');
 if(!Array.isArray(charges)||!Array.isArray(reservations)||charges.length+reservations.length>10000)return blocked('ledger_invalid');
 let debit=untrackedUsageBoundMicrousd;const ids=new Set();
 for(const row of [...charges,...reservations]){
  if(!row||typeof row.id!=='string'||!/^[A-Za-z0-9_-]{1,80}$/.test(row.id)||ids.has(row.id)||!integer(row.microusd))return blocked('ledger_invalid');
  ids.add(row.id);debit+=row.microusd;if(!integer(debit))return blocked('ledger_overflow');
 }
 const remaining=Math.max(0,snapshotMicrousd-debit),after=remaining-LARGE_RESERVE;
 const alert=after<FLOOR?'block':after<=CRITICAL?'critical':after<=WARN?'warning':'normal';
 return {status:'estimate',reason:null,remainingMicrousd:remaining,estimatedAfterNextMicrousd:after,alert,canReserve:after>=FLOOR&&reservations.length===0,liveAllowed:false};
}
