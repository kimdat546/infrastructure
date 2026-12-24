// Project each independent source to bounded scalars before using the Cache API.
// No provider URL/identifier, error string, object metadata or repository name is persisted.
import {boundedClient,CALL_TIMEOUT_MS,FRESH_SECONDS,GITHUB_OWNER,readAccountId,REFRESH_BUDGET_MS,RETRY_SECONDS,
  type CacheLike,type LiveEnv} from './live';
import {hourlyEvidence} from './hourly-evidence';

const GH='https://api.github.com', CF='https://api.cloudflare.com/client/v4';
const infra=GITHUB_OWNER+'/infrastructure', ciPath='.github/workflows/ci.yml';
const RECENT=/^recent\/[0-9]{8}T[0-9]{6}Z-[0-9a-f]{16}\.cms$/;
const expiryDates=[{id:'hosting',date:'2027-08-18'},{id:'vps',date:'2027-11-29'}] as const;
type State='success'|'failure'|'running'|null;
type CI={state:State;finished_unix:number|null};
const noCI=():CI=>({state:null,finished_unix:null});
const period=(ms:number)=>new Date(ms).toISOString().slice(0,7);
function bad():never{throw Error('unavailable');}
function obj(x:unknown):x is Record<string,unknown>{return !!x&&typeof x==='object'&&!Array.isArray(x);}
function natural(x:unknown):x is number{return Number.isSafeInteger(x)&&(x as number)>=0;}
function stamp(x:unknown,now:number):number{
  if(typeof x!=='string'||!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z$/.test(x))return bad();
  const ms=Date.parse(x),s=Math.floor(ms/1000);
  if(!natural(s)||s===0||s>now||new Date(ms).toISOString().slice(0,19)!==x.slice(0,19))return bad();
  return s;
}

type Call=ReturnType<typeof boundedClient>;
async function gh(call:Call,token:string|undefined,path:string){
  if(!token)return bad();
  const r=await call(GH+path,{method:'GET',cache:'no-store',headers:{authorization:'Bearer '+token,
    accept:'application/vnd.github+json','user-agent':'infra-dashboard-worker','x-github-api-version':'2022-11-28'}},'github:services');
  if(r.status!==200||!obj(r.body))return bad();
  return r.body;
}

// GitHub documents date-only rows; the actual report also uses UTC seconds.
// Normalize both to day before duplicate detection (including case and owner aliases).
function billingDay(value:unknown,month:string):string{
  if(typeof value!=='string'||!/^\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}:\d{2}Z)?$/.test(value)||
    value.slice(0,7)!==month)return bad();
  const ms=Date.parse(value);
  if(!Number.isFinite(ms)||new Date(ms).toISOString().slice(0,value.length===10?10:19)!==value.slice(0,value.length===10?10:19))return bad();
  return value.slice(0,10);
}
function billingRepo(value:unknown):string{
  if(typeof value!=='string')return bad();
  const lower=value.toLowerCase(),full=lower.includes('/')?lower:GITHUB_OWNER+'/'+lower;
  if(!full.startsWith(GITHUB_OWNER+'/')||!/^[-\w.]{1,100}$/.test(full.slice(GITHUB_OWNER.length+1))||
    /\/(?:\.|\.\.)$/.test(full))return bad();
  return full;
}
async function minutes(call:Call,token:string|undefined,month:string){
  const [year,m]=month.split('-');
  const report=await gh(call,token,'/users/'+GITHUB_OWNER+'/settings/billing/usage?year='+year+'&month='+Number(m));
  const rows=report.usageItems;
  if(!Array.isArray(rows)||rows.length===0||rows.length>25_000)return bad();
  const totals=new Map<string,number>(),seen=new Set<string>();
  for(const row of rows){
    if(!obj(row)||typeof row.product!=='string'||!row.product||
      typeof row.unitType!=='string'||!row.unitType||typeof row.sku!=='string'||!row.sku||
      !['quantity','discountAmount','grossAmount','netAmount','pricePerUnit'].every(k=>
        typeof row[k]==='number'&&Number.isFinite(row[k])&&(row[k] as number)>=0))return bad();
    const day=billingDay(row.date,month);
    if(row.product.toLowerCase()!=='actions')continue;
    const full=billingRepo(row.repositoryName),sku=row.sku.toLowerCase();
    const key=JSON.stringify([day,full,sku]);
    if(seen.has(key))return bad();
    seen.add(key);
    const unit=row.unitType.toLowerCase();
    if(unit!=='minutes'){
      // Known non-minute storage lines are not runner usage. Unknown units cannot prove a total.
      if(['gb-hours','gb-months','gigabyte-hours','gigabyte-months','gigabytehours','gigabytes','gigabytemonths'].includes(unit))continue;
      return bad();
    }
    if(!natural(row.quantity))return bad();
    const sum=(totals.get(full)??0)+row.quantity;
    if(!natural(sum))return bad();
    totals.set(full,sum);
  }
  if(totals.size>14)return bad();
  let sum=0;
  for(const [full,qty] of totals){
    const repo=await gh(call,token,'/repos/'+full);
    if(typeof repo.full_name!=='string'||repo.full_name.toLowerCase()!==full||
      !['public','private'].includes(String(repo.visibility))||repo.private!==(repo.visibility==='private'))return bad();
    if(repo.private)sum+=qty;
  }
  return natural(sum)?sum:bad();
}

// Check the authenticated account's plan separately from monthly usage. A
// verified Free/Pro plan is not proof of a minute allowance: current GitHub
// docs express included compute in dollars shared with other compute products.
// Cache only this boolean evidence, never the name or full /user response.
async function planKnown(call:Call,token:string|undefined):Promise<true>{
  const user=await gh(call,token,'/user');
  if(typeof user.login!=='string'||user.login.toLowerCase()!==GITHUB_OWNER||
    !obj(user.plan)||typeof user.plan.name!=='string'||
    !['free','pro'].includes(user.plan.name.toLowerCase()))return bad();
  return true;
}

// updated_at on a workflow run is *not* a finish time. Use only completed
// jobs of the exact run attempt; incomplete job evidence leaves the time null.
async function ci(call:Call,token:string|undefined,now:number):Promise<CI>{
  const base='/repos/'+infra+'/actions';
  const listing=await gh(call,token,base+'/workflows/ci.yml/runs?branch=main&event=push&per_page=1');
  if(!natural(listing.total_count)||listing.total_count<1||!Array.isArray(listing.workflow_runs)||listing.workflow_runs.length!==1)return bad();
  const r=listing.workflow_runs[0];
  if(!obj(r)||!natural(r.id)||r.id===0||!natural(r.run_attempt)||r.run_attempt===0||r.head_branch!=='main'||r.event!=='push'||
    r.path!==ciPath||!obj(r.repository)||r.repository.full_name!==infra)return bad();
  if(['queued','in_progress','requested','pending','waiting'].includes(String(r.status))&&r.conclusion===null)return {state:'running',finished_unix:null};
  if(r.status!=='completed')return bad();
  const state=r.conclusion==='success'?'success':['failure','timed_out','action_required','startup_failure'].includes(String(r.conclusion))?'failure':null;
  if(!state)return bad();
  try{
    const seen=new Set<number>();let expected=-1,finished=0;
    for(let page=1;page<=4;page++){
      const j=await gh(call,token,base+'/runs/'+r.id+'/attempts/'+r.run_attempt+'/jobs?per_page=100&page='+page);
      if(!natural(j.total_count)||j.total_count<1||j.total_count>400||(expected!==-1&&expected!==j.total_count)||
        !Array.isArray(j.jobs)||j.jobs.length!==Math.min(100,j.total_count-seen.size))return bad();
      expected=j.total_count;
      for(const job of j.jobs){
        if(!obj(job)||!natural(job.id)||job.id===0||job.run_id!==r.id||job.status!=='completed'||seen.has(job.id))return bad();
        seen.add(job.id);finished=Math.max(finished,stamp(job.completed_at,now));
      }
      if(seen.size===expected)return {state,finished_unix:finished};
    }
  }catch{/* State remains independently verified. */}
  return {state,finished_unix:null};
}

async function backup(call:Call,token:string|undefined,now:number){
  if(!token)return bad();
  const account=await readAccountId(call,token);
  const root=CF+'/accounts/'+account+'/r2/buckets/vaultwarden-backups/objects';
  const seen=new Set<string>();let cursor='',newest:number|null=null;
  for(let page=0;page<8;page++){
    const q=new URLSearchParams({prefix:'recent/',per_page:'100'});if(cursor)q.set('cursor',cursor);
    const res=await call(root+'?'+q,{method:'GET',cache:'no-store',headers:{authorization:'Bearer '+token,accept:'application/json'}},'cloudflare:backups');
    const b=res.body,info=b?.result_info;
    if(res.status!==200||b?.success!==true||!Array.isArray(b.result)||b.result.length>100||!obj(info)||
      typeof info.is_truncated!=='boolean'||(info.delimited!==undefined&&(!Array.isArray(info.delimited)||info.delimited.length)))return bad();
    for(const item of b.result){
      if(!obj(item)||typeof item.key!=='string'||!item.key.startsWith('recent/'))return bad();
      if(!RECENT.test(item.key))continue;
      newest=Math.max(newest??0,stamp(item.last_modified,now));
    }
    if(!info.is_truncated)return newest;
    if(!b.result.length||typeof info.cursor!=='string'||!info.cursor||info.cursor.length>2048||seen.has(info.cursor))return bad();
    seen.add(cursor=info.cursor);
  }
  return bad(); // never return a newest-so-far from partial pagination
}

type Evidence<T>={at:number;v:T};
export async function servicesRead(env:LiveEnv,cache:CacheLike,fetcher:typeof fetch=fetch,clock=Date.now,timeout=CALL_TIMEOUT_MS){
  const start=clock(),now=Math.floor(start/1000),month=period(start);
  const call=boundedClient(async(url,init)=>{
    const r=await fetcher(url,{...init,cache:'no-store'});
    // The billing report has no documented paging; a Link here would be a partial report.
    if(r.redirected||(url.includes('/settings/billing/usage?')&&r.headers.has('link'))){
      void r.body?.cancel().catch(()=>{});return bad();
    }
    return r;
  },Date.now()+REFRESH_BUDGET_MS,timeout);
  async function part<T>(key:string,empty:T,valid:(v:unknown)=>boolean,partial:(v:T)=>boolean,load:()=>Promise<T>):Promise<Evidence<T>>{
    const fallback={at:now,v:empty};
    try{return await hourlyEvidence(cache,'https://infra.hypercoding.dev/__infra-cache/services-v2/'+key,now,x=>{
      if(!obj(x)||Object.keys(x).length!==2||!natural(x.at)||x.at>now||now-x.at>=FRESH_SECONDS||!valid(x.v))return bad();
      return {at:x.at,v:x.v as T};
    },async()=>{try{return {at:now,v:await load()};}catch{return fallback;}},1024,e=>partial(e.v)?RETRY_SECONDS:FRESH_SECONDS);}
    catch{return fallback;}
  }
  const [a,c,b]=await Promise.all([
    part<number|null>('private/'+month,null,x=>x===null||natural(x),v=>v===null,()=>minutes(call,env.GH_READ_TOKEN,month)),
    part<CI>('ci',noCI(),x=>obj(x)&&Object.keys(x).length===2&&
      [null,'success','failure','running'].includes(x.state as State)&&
      (x.finished_unix===null||(x.state!==null&&x.state!=='running'&&natural(x.finished_unix)&&x.finished_unix>0&&x.finished_unix<=now)),
      v=>v.finished_unix===null,()=>ci(call,env.GH_READ_TOKEN,now)),
    part<number|null>('backup',null,x=>x===null||natural(x)&&x>0&&x<=now,v=>v===null,()=>backup(call,env.CF_READ_TOKEN,now)),
    part<true|null>('plan',null,x=>x===null||x===true,v=>v===null,()=>planKnown(call,env.GH_READ_TOKEN))
  ]);
  // Even a verified plan does not establish a numeric included-minute allowance.
  // Do not let a /user denial discard otherwise validated private_minutes.
  return {observed_unix:Math.min(a.at,b.at,c.at),actions:{private_minutes:period(clock())===month?a.v:null,included_minutes:null},
    ci:c.v,backup:{last_success_unix:b.v},expiries:expiryDates};
}
