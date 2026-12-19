// Pure decoder shared by the browser, Worker and native Node preflight.
// Keep this module independent of the browser transport. Do not substitute demo data.
export const ids=['overview','compute','machines','projects','network','finops','activity','policies'] as const;
type Offline={schema_version:1;source:'unconnected';observed_at_utc:null;sections:{id:typeof ids[number];status:'not_connected';records:null}[];policy:{incremental_cash_target_usd:0;actual_invoice_usd:null;quota_baseline_complete:false;new_jobs_allowed:false}};
const metrics=['workers','pages','d1','r2','zones','access','tunnels'] as const;
export type Inventory={
  schema_version:2; source:'cloudflare_inventory'; observed_unix:number; stale:boolean;
  counts:Record<typeof metrics[number],number|null>; policy:Offline['policy'];
};
export type Providers=Omit<Inventory,'schema_version'|'source'>&{
  schema_version:3;source:'provider_inventory';
  github:{public:number;private:number;archived:number;total:number};
  // All null when no deployment source is connected (live Worker data): unknown, not zero.
  vercel:{projects:number;ready:number;failed:number;missing:number;other:number}|
    {projects:null;ready:null;failed:null;missing:null;other:null};
  billing:{subscriptions:number|null;usage:'readable'|'denied'|'unknown';credits:'readable'|'denied'|'unknown';costs:'readable'|'not_found'|'unknown'};
};
type Totals={requests:number;errors:number;subrequests:number};
export type Measured=Omit<Providers,'schema_version'>&{
  schema_version:4;traffic:{start:number;end:number;account:Totals;dashboard:Totals};
};
// A day outside the Workers analytics retention window is [date,null,null,null].
export type Day=[number,number,number,number]|[number,null,null,null];
export type Historical=Omit<Measured,'schema_version'>&{schema_version:5;days:Day[]};
export type Compared=Omit<Historical,'schema_version'>&{
  schema_version:6;
  reference:{basis:'owner_reported_workers_free';daily_requests:100000;reset_unix:number;
    window_closed:boolean;threshold_pct:70|90|100|null;verified_remaining:null};
};
export type Snapshot=Offline|Inventory|Providers|Measured|Historical|Compared;
function validateReference(v:unknown,traffic:Measured['traffic'],stale:boolean){
  const n=traffic.account.requests;
  const threshold=n>=100000?100:n>=90000?90:n>=70000?70:null;
  if(!exact(v,['basis','daily_requests','reset_unix','window_closed','threshold_pct','verified_remaining']) ||
     v.basis!=='owner_reported_workers_free' || v.daily_requests!==100000 ||
     v.reset_unix!==traffic.start+86400 || typeof v.window_closed!=='boolean' ||
     (stale&&!v.window_closed) || v.threshold_pct!==threshold || v.verified_remaining!==null)
    throw Error('Invalid daily reference');
}
function validateDays(input:unknown,observed:number) {
  const midnight=observed-observed%86400;
  let available=false;
  if(!Array.isArray(input) || input.length!==30 || !input.every((day,i)=>{
    if(!Array.isArray(day) || day.length!==4 || day[0]!==midnight-(30-i)*86400) return false;
    // Unavailable (retention) days may only precede available ones.
    if(day.slice(1).every(n=>n===null)) return !available;
    available=true;
    return day.slice(1).every(n=>Number.isInteger(n)&&n>=0&&n<=2147483647) && day[2]<=day[1];
  }))
    throw Error('Invalid daily totals');
}
function totals(v:unknown):v is Totals {
  return exact(v,['requests','errors','subrequests']) &&
    Object.values(v).every(x=>typeof x==='number' && Number.isInteger(x) && x>=0 && x<=2147483647) &&
    Number(v.errors)<=Number(v.requests);
}
function validateTraffic(t:unknown,observed:number) {
  if (!exact(t,['start','end','account','dashboard']) ||
      t.start!==observed-observed%86400 || t.end!==observed-observed%60 || t.start>=t.end ||
      !totals(t.account) || !totals(t.dashboard) || t.dashboard.requests>t.account.requests ||
      t.dashboard.errors>t.account.errors || t.dashboard.subrequests>t.account.subrequests)
    throw Error('Invalid traffic window');
}
function count(n:unknown):n is number {
  return typeof n==='number' && Number.isInteger(n) && n>=0 && n<=1000000;
}
function validateProviders(v:Record<string,unknown>){
  const g=v.github,b=v.billing,d=v.vercel;
  if (!exact(g,['public','private','archived','total']) || !count(g.public) || !count(g.private) ||
      !count(g.archived) || !count(g.total) || g.public+g.private!==g.total || g.archived>g.total)
    throw Error('Invalid repository totals');
  const deployments=['projects','ready','failed','missing','other'];
  if (!exact(d,deployments) || !(deployments.every(k=>d[k]===null) || (count(d.projects) && count(d.ready) &&
      count(d.failed) && count(d.missing) && count(d.other) && d.ready+d.failed+d.missing+d.other===d.projects)))
    throw Error('Invalid deployment totals');
  const probe=(n:unknown,reason:string)=>n==='readable'||n==='unknown'||n===reason;
  if (!exact(b,['subscriptions','usage','credits','costs']) || !(b.subscriptions===null || count(b.subscriptions)) ||
      !probe(b.usage,'denied') || !probe(b.credits,'denied') || !probe(b.costs,'not_found'))
    throw Error('Invalid billing evidence');
}
function exact(v:unknown,keys:readonly string[]):v is Record<string,unknown>{
  return typeof v==='object'&&v!==null&&!Array.isArray(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(v,k));
}
export function decode(input:unknown):Snapshot{
  if(!input || typeof input!=='object' || Array.isArray(input))throw Error('Invalid evidence');
  const v=input as Record<string,unknown>;
  const p=v.policy;
  if(!exact(p,['incremental_cash_target_usd','actual_invoice_usd','quota_baseline_complete','new_jobs_allowed'])||p.incremental_cash_target_usd!==0||p.actual_invoice_usd!==null||p.quota_baseline_complete!==false||p.new_jobs_allowed!==false)throw Error('Invalid API policy');
  if(v.schema_version===2 || v.schema_version===3 || v.schema_version===4 || v.schema_version===5 || v.schema_version===6){
    const expanded=v.schema_version!==2;
    const fields=['schema_version','source','observed_unix','stale','counts','policy'];
    if(expanded) fields.push('github','vercel','billing');
    if(v.schema_version>=4) fields.push('traffic');
    if(v.schema_version>=5) fields.push('days');
    if(v.schema_version===6) fields.push('reference');
    if(!exact(v,fields) || v.source!==(expanded?'provider_inventory':'cloudflare_inventory') ||
       typeof v.stale!=='boolean' || typeof v.observed_unix!=='number' ||
       !Number.isSafeInteger(v.observed_unix) || v.observed_unix<1700000000 || v.observed_unix>4294967295 ||
       !exact(v.counts,metrics) || !Object.values(v.counts).every(n=>n===null || count(n))) throw Error('Invalid inventory');
    if(expanded) validateProviders(v);
    if(v.schema_version>=5) validateDays(v.days,v.observed_unix);
    if(v.schema_version>=4) validateTraffic(v.traffic,v.observed_unix);
    if(v.schema_version===6) validateReference(v.reference,v.traffic as Measured['traffic'],v.stale);
    return v as Inventory|Providers|Measured|Historical|Compared;
  }
  if(!exact(v,['schema_version','source','observed_at_utc','sections','policy'])||v.schema_version!==1||v.source!=='unconnected'||v.observed_at_utc!==null||!Array.isArray(v.sections)||v.sections.length!==ids.length)throw Error('Invalid API evidence');
  const seen=new Set<string>();
  for(const s of v.sections){
    if(!exact(s,['id','status','records'])||typeof s.id!=='string'||!ids.some(id=>id===s.id)||seen.has(s.id)||s.status!=='not_connected'||s.records!==null)throw Error('Invalid API section');
    seen.add(s.id);
  }
  return v as Snapshot;
}
