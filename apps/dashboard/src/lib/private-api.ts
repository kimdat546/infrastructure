// Private evidence contract v1: unconnected only, never a synthetic fallback.
export const ids=['overview','compute','machines','projects','network','finops','activity','policies'] as const;
export type Snapshot={schema_version:1;source:'unconnected';observed_at_utc:null;sections:{id:typeof ids[number];status:'not_connected';records:null}[];policy:{incremental_cash_target_usd:0;actual_invoice_usd:null;quota_baseline_complete:false;new_jobs_allowed:false}};
function exact(v:unknown,keys:readonly string[]):v is Record<string,unknown>{
  return typeof v==='object'&&v!==null&&!Array.isArray(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(v,k));
}
export function decode(v:unknown):Snapshot{
  if(!exact(v,['schema_version','source','observed_at_utc','sections','policy'])||v.schema_version!==1||v.source!=='unconnected'||v.observed_at_utc!==null||!Array.isArray(v.sections)||v.sections.length!==ids.length)throw Error('Invalid API evidence');
  const seen=new Set<string>();
  for(const s of v.sections){
    if(!exact(s,['id','status','records'])||typeof s.id!=='string'||!ids.some(id=>id===s.id)||seen.has(s.id)||s.status!=='not_connected'||s.records!==null)throw Error('Invalid API section');
    seen.add(s.id);
  }
  const p=v.policy;
  if(!exact(p,['incremental_cash_target_usd','actual_invoice_usd','quota_baseline_complete','new_jobs_allowed'])||p.incremental_cash_target_usd!==0||p.actual_invoice_usd!==null||p.quota_baseline_complete!==false||p.new_jobs_allowed!==false)throw Error('Invalid API policy');
  return v as Snapshot;
}
export async function loadSnapshot(signal:AbortSignal):Promise<Snapshot>{
  const r=await fetch('/api/v1/dashboard',{credentials:'same-origin',cache:'no-store',redirect:'error',headers:{accept:'application/json'},signal});
  if(r.status===401||r.status===403)throw Error('Access denied');
  if(!r.ok||r.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='application/json')throw Error('API unavailable');
  const text=await r.text();
  if(text.length>32768)throw Error('Invalid API evidence');
  return decode(JSON.parse(text));
}
