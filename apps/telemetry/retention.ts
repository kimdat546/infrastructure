// Receiver-driven retention. No cron or scheduled trigger: a signed request
// claims the hourly slot with one conditional upsert, then deletes bounded batches.
// Self-contained so Node QA can import it directly.
export type Retention={sampleDays:number;auditDays:number;intervalS:number;batch:number};
export const SAMPLE_RETENTION_DAYS=30;
export const AUDIT_RETENTION_DAYS=90;
export const PRUNE_INTERVAL_S=3600;
export const PRUNE_BATCH=500;
export const retention:Retention={sampleDays:SAMPLE_RETENTION_DAYS,auditDays:AUDIT_RETENTION_DAYS,
  intervalS:PRUNE_INTERVAL_S,batch:PRUNE_BATCH};
// Must equal the node CHECK in audit.sql; the IN lets the audit prune use audit_by_node_time.
export const AUDIT_NODES=['thinkpad-e480','vps','mac'] as const;
type Run={run():Promise<{meta:{changes:number}}>};
export type PruneDB={prepare(sql:string):{bind(...args:unknown[]):Run}};
export type Pruned={ran:false}|{ran:true;samples:number;audit:number};

const claimSql="INSERT INTO telemetry_meta(key,value) VALUES('last_prune',?) "+
  'ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE excluded.value>=telemetry_meta.value+?';
const samplesSql='DELETE FROM machine_metrics WHERE (observed,node) IN '+
  '(SELECT observed,node FROM machine_metrics WHERE observed<? ORDER BY observed LIMIT ?)';
const auditSql='DELETE FROM agent_audit WHERE id IN (SELECT id FROM agent_audit WHERE node IN ('+
  AUDIT_NODES.map(n=>"'"+n+"'").join(',')+') AND received<? LIMIT ?)';

const positive=(n:number,max:number)=>Number.isSafeInteger(n)&&n>0&&n<=max;
export async function prune(db:PruneDB,now:number,cfg:Retention=retention):Promise<Pruned>{
  if(!Number.isSafeInteger(now)||!positive(cfg.sampleDays,3650)||!positive(cfg.auditDays,3650)||
     !positive(cfg.intervalS,86400)||!positive(cfg.batch,5000))throw Error('invalid retention');
  // D1 serializes writes, so only one concurrent request sees changes===1 per interval.
  const claim=await db.prepare(claimSql).bind(now,cfg.intervalS).run();
  if(claim.meta.changes!==1)return {ran:false};
  const samples=await db.prepare(samplesSql).bind(now-cfg.sampleDays*86400,cfg.batch).run();
  const audit=await db.prepare(auditSql).bind(now-cfg.auditDays*86400,cfg.batch).run();
  return {ran:true,samples:samples.meta.changes,audit:audit.meta.changes};
}
