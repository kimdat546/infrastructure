// Single-host durable journal; trusted private local directory, no shared-runner claim.
import {openSync,closeSync,writeFileSync,readFileSync,fsyncSync,renameSync,unlinkSync,lstatSync,mkdirSync,readdirSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {randomUUID,createHash} from 'node:crypto';
import {ownership,protectedNames} from './adapter.mjs';
const id=v=>typeof v==='string'&&/^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$/.test(v);
const name=v=>typeof v==='string'&&/^infra-probe-[a-f0-9]{16}$/.test(v);
const digest=v=>createHash('sha256').update(JSON.stringify(v)).digest('hex');
const syncDir=p=>{const fd=openSync(p,'r');try{fsyncSync(fd)}finally{closeSync(fd)}};
function store(root){
 root=resolve(root);mkdirSync(root,{mode:0o700,recursive:true});const st=lstatSync(root);
 if(!st.isDirectory()||st.isSymbolicLink()||(st.mode&0o077)!==0||(process.getuid&&st.uid!==process.getuid()))throw Error('private_directory_required');
 const lock=join(root,'exclusive.lock'), journal=join(root,'journal.json');
 function read(){
  const names=readdirSync(root);if(names.some(n=>n.startsWith('journal.tmp-')))throw Error('incomplete_write_manual_review');
  if(!names.includes('journal.json'))return null;
  const s=lstatSync(journal);if(!s.isFile()||s.size>1048576||(s.mode&0o077)!==0)throw Error('invalid_journal_file');
  const envelope=JSON.parse(readFileSync(journal,'utf8'));
  if(envelope.version!==1||!envelope.record||digest(envelope.record)!==envelope.checksum)throw Error('journal_corrupt');
  return envelope.record;
 }
 function acquire(){
  const token=randomUUID();let fd;
  try{fd=openSync(lock,'wx',0o600)}catch(e){if(e.code==='EEXIST')throw Error('exclusive_lock_held');throw e}
  try{writeFileSync(fd,token);fsyncSync(fd)}finally{closeSync(fd)}syncDir(root);
  let released=false;
  const assertLock=()=>{if(released||readFileSync(lock,'utf8')!==token)throw Error('lock_lost')};
  function save(record){
   assertLock();const tmp=join(root,'journal.tmp-'+randomUUID());const f=openSync(tmp,'wx',0o600);
   try{writeFileSync(f,JSON.stringify({version:1,record,checksum:digest(record)})+'\n');fsyncSync(f)}finally{closeSync(f)}
   renameSync(tmp,journal);syncDir(root);return record;
  }
  function start({jobName,account,rows,complete}={}){
   assertLock();const prior=read();if(prior&&prior.state!=='closed')throw Error('unresolved_job');
   if(!name(jobName)||!id(account)||complete!==true||!Array.isArray(rows)||rows.length>1000||rows.some(r=>!id(r.id)||typeof r.name!=='string'||r.name.length>128||r.name===jobName)||new Set(rows.map(r=>r.id)).size!==rows.length)throw Error('invalid_baseline');
   // The request identity is persisted BEFORE any future create could be sent.
   return save({state:'create_pending',name:jobName,account,requestKey:randomUUID(),baselineIds:rows.map(r=>r.id),baselineNames:rows.map(r=>r.name),resourceId:null,receiptBound:false,ttlVerified:false});
  }
  function receipt({requestKey,account,resourceId,displayName,ttlVerified,deadline,observedAt}={}){
   assertLock();const r=read();if(!r||r.state!=='create_pending'||requestKey!==r.requestKey||account!==r.account||!id(resourceId))throw Error('receipt_unbound');
   // Keep the returned ID even when TTL or display name is invalid. Never adopt by name.
   const bound=displayName===r.name&&!protectedNames.includes(String(displayName).toLowerCase())&&!r.baselineIds.includes(resourceId)&&!r.baselineNames.includes(displayName);
   const ttl=bound&&ttlVerified===true&&Number.isSafeInteger(deadline)&&Number.isSafeInteger(observedAt)&&deadline>observedAt&&deadline<=observedAt+3600000;
   return save({...r,resourceId,receiptBound:bound,ttlVerified:ttl,deadline:ttl?deadline:null,observedAt:ttl?observedAt:null,state:ttl?'owned':'reconcile'});
  }
  function exec({row,now}={}){
   assertLock();const r=read();if(!r||r.state!=='owned'||!ownership(r,row)||row.status!=='running'||row.deadline!==r.deadline||!Number.isSafeInteger(now)||now<r.observedAt||now>=r.observedAt+300000||now+300000>r.deadline)throw Error('exec_gate');
   return save({...r,state:'exec_pending'});
  }
  function cleanup(){assertLock();const r=read();if(!r||!['owned','exec_pending','reconcile'].includes(r.state)||!r.receiptBound)throw Error('cleanup_unowned');return save({...r,state:'cleanup_pending'})}
  function close({account,rows,complete}={}){
   assertLock();const r=read();if(!r||!['cleanup_pending','reconcile'].includes(r.state)||!r.receiptBound||!id(r.resourceId)||account!==r.account||complete!==true||!Array.isArray(rows)||rows.some(x=>!id(x.id)||typeof x.name!=='string'||x.id===r.resourceId||x.name===r.name)||new Set(rows.map(x=>x.id)).size!==rows.length)throw Error('absence_not_verified');
   return save({...r,state:'closed',cleanupVerified:true});
  }
  function release(){assertLock();unlinkSync(lock);syncDir(root);released=true}
  return {start,receipt,exec,cleanup,close,release};
 }
 return {read,acquire};
}
function recover(record,{account,rows,complete}={}){
 if(!record)return {action:'no_journal',blockNewJobs:false};
 if(record.state==='closed')return {action:'closed',blockNewJobs:false};
 if(account!==record.account||complete!==true||!Array.isArray(rows)||rows.some(r=>!id(r.id)||typeof r.name!=='string')||new Set(rows.map(r=>r.id)).size!==rows.length)return {action:'inventory_unverified',blockNewJobs:true};
 if(!record.receiptBound)return {action:'manual_reconcile_no_retry',blockNewJobs:true};
 const row=rows.find(r=>r.id===record.resourceId);
 if(!row)return {action:'verify_absence_manually',blockNewJobs:true};
 return {action:ownership(record,row)?'review_owned_cleanup':'identity_mismatch',blockNewJobs:true};
}
export {store,recover};
