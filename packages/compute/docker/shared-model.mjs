// Pure model for a future single SQLite Durable Object transaction. No remote I/O.
const valid=x=>typeof x==='string'&&/^[a-zA-Z0-9_-]{1,80}$/.test(x);
function initial(){return {epoch:0,holder:null,job:null,phase:'idle',expiresAt:null,reservedMicrousd:0}}
function apply(s,e,now){
 if(!Number.isSafeInteger(now)||now<0||!s||!e)throw Error('invalid');
 if(e.type==='acquire'){
  if(s.phase!=='idle'||s.holder!==null||!valid(e.holder)||!valid(e.job)||e.evidenceVerified!==true||e.reserve!==69984||!Number.isSafeInteger(s.epoch)||s.epoch>=Number.MAX_SAFE_INTEGER)throw Error('acquire_blocked');
  return {...s,epoch:s.epoch+1,holder:e.holder,job:e.job,phase:'reserved',expiresAt:now+300000,reservedMicrousd:e.reserve};
 }
 if(s.phase==='idle'||s.holder!==e.holder||s.job!==e.job||s.epoch!==e.epoch)throw Error('stale_fence');
 if(now>=s.expiresAt)throw Error('expired_manual_reconcile');
 const next={reserved:{intent:'create_pending'},create_pending:{receipt:'owned',uncertain:'reconcile'},owned:{exec:'exec_pending',cleanup:'cleanup_pending'},exec_pending:{cleanup:'cleanup_pending',uncertain:'reconcile'},cleanup_pending:{uncertain:'reconcile'},reconcile:{}};
 if(e.type==='close'&&s.phase==='cleanup_pending'&&e.absenceVerified===true)return {...initial(),epoch:s.epoch};
 const phase=next[s.phase]?.[e.type];if(!phase)throw Error('invalid_transition');
 return {...s,phase};
}
function recovery(s,now){return {blockNewJobs:s.phase!=='idle',expired:s.expiresAt!==null&&now>=s.expiresAt,automaticTakeover:false,automaticMutation:false}}
function sendLive(){throw Error('shared_transport_disabled')}
export {initial,apply,recovery,sendLive};
