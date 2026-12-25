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
type Usage={private_minutes:number|null;compute_used_usd:number|null};
const noUsage=():Usage=>({private_minutes:null,compute_used_usd:null});
// Work with the parsed numbers' decimal representations, not binary floating
// point addition. Retain all digits (including scientific notation), sum using
// integers, then round the aggregate once to six fractional places.
type Decimal={digits:bigint;scale:number};
const zero=():Decimal=>({digits:0n,scale:0});
function decimal(value:number):Decimal{
  const [mantissa,power='0']=value.toString().split('e');
  const [whole,fraction='']=mantissa.split('.');
  const scale=fraction.length-Number(power);
  const digits=BigInt(whole+fraction);
  return scale<0?{digits:digits*10n**BigInt(-scale),scale:0}:{digits,scale};
}
function add(total:Decimal,row:Decimal){
  const scale=Math.max(total.scale,row.scale);
  total.digits=total.digits*10n**BigInt(scale-total.scale)+row.digits*10n**BigInt(scale-row.scale);
  total.scale=scale;
}
function micros(value:Decimal):bigint{
  if(value.scale<=6)return value.digits*10n**BigInt(6-value.scale);
  const divisor=10n**BigInt(value.scale-6);
  return (value.digits+divisor/2n)/divisor;
}
function toUsd(value:Decimal):number|null{
  const micro=micros(value);
  if(micro>BigInt(Number.MAX_SAFE_INTEGER))return null;
  const amount=Number(micro)/1e6;
  return micros(decimal(amount))===micro?amount:null;
}
// Documented shared-compute products and SKUs:
// https://docs.github.com/en/billing/reference/product-and-sku-names
// https://docs.github.com/en/billing/concepts/product-billing/cloud-and-local-sandboxes
const sandboxCompute=new Set(['sandbox_linux','sandboxes for github copilot: linux']);
const sandboxMemory=new Set(['sandbox_memory','sandboxes for github copilot: memory']);
const sandboxStorage=new Set(['sandbox_snapshot','sandboxes for github copilot: snapshot']);
// The official included-usage and SKU tables assign these products separate
// allowances/AI credits/licences, not the shared compute allowance.
const separateProducts=new Set(['packages','codespaces','ghas','ghec']);
const separateCopilot=new Set(['coding_agent_ai_credit','code_review_premium_request','copilot_access_pay_as_you_go',
  'copilot_ai_credit','copilot_enterprise','copilot_for_business','copilot_standalone']);
const storageSkus=new Set(['actions storage','actions_storage','actions cache storage','actions_cache_storage',
  'actions custom image storage','actions_custom_image_storage']);
const storageUnits=new Set(['gb-hours','gb-months','gigabyte-hours','gigabyte-months','gigabytehours','gigabytes','gigabytemonths']);

async function usage(call:Call,token:string|undefined,month:string):Promise<Usage>{
  const [year,m]=month.split('-');
  const report=await gh(call,token,'/users/'+GITHUB_OWNER+'/settings/billing/usage?year='+year+'&month='+Number(m));
  const rows=report.usageItems;
  if(!Array.isArray(rows)||rows.length===0||rows.length>25_000)return bad();
  const totals=new Map<string,{qty:number;gross:Decimal}>(),seen=new Set<string>();
  let completeCompute=true;
  const compute=zero();
  const seenSandbox=new Set<string>();
  for(const row of rows){
    if(!obj(row)||typeof row.product!=='string'||!row.product)return bad();
    const day=billingDay(row.date,month),product=row.product.toLowerCase();
    const valid=typeof row.unitType==='string'&&!!row.unitType&&typeof row.sku==='string'&&!!row.sku&&
      ['quantity','discountAmount','grossAmount','netAmount','pricePerUnit'].every(k=>
        typeof row[k]==='number'&&Number.isFinite(row[k])&&(row[k] as number)>=0);
    if(!valid){
      if(product==='actions')return bad();
      // Unclassifiable non-Actions evidence affects only the shared compute estimate.
      completeCompute=false;continue;
    }
    const sku=(row.sku as string).toLowerCase(),unit=(row.unitType as string).toLowerCase();
    if(product!=='actions'){
      if(separateProducts.has(product)||(product==='copilot'&&separateCopilot.has(sku)))continue;
      if(product!=='sandbox'){completeCompute=false;continue;}
      // Cloud sandbox use is billed to the owner even without a repository.
      // Require a documented SKU + compatible unit, never guess an unfamiliar row.
      try{
        if(row.organizationName!==undefined&&row.organizationName!==null&&row.organizationName!==''&&
          (typeof row.organizationName!=='string'||row.organizationName.toLowerCase()!==GITHUB_OWNER))return bad();
        const full=row.repositoryName===undefined||row.repositoryName===null||row.repositoryName===''?'':billingRepo(row.repositoryName);
        const meter=unit.replace(/[ -]/g,'');
        const kind=sandboxCompute.has(sku)?'cpu':sandboxMemory.has(sku)?'memory':sandboxStorage.has(sku)?'storage':null;
        if(!kind)return bad();
        const key=JSON.stringify([day,full,kind]);
        if(seenSandbox.has(key))return bad();
        seenSandbox.add(key);
        if(kind==='cpu'&&['vcpusecond','vcpuseconds'].includes(meter)||
          kind==='memory'&&['gibsecond','gibseconds','gibibytesecond','gibibyteseconds'].includes(meter)){
          add(compute,decimal(row.grossAmount as number));continue;
        }
        if(kind==='storage'&&['gibmonth','gibmonths','gibibytemonth','gibibytemonths'].includes(meter))continue;
        return bad();
      }catch{completeCompute=false;continue;}
    }
    const full=billingRepo(row.repositoryName);
    const key=JSON.stringify([day,full,sku]);
    if(seen.has(key))return bad();
    seen.add(key);
    if(unit!=='minutes'){
      // Known non-minute storage lines are not runner usage. Unknown units cannot prove a total.
      if(storageUnits.has(unit))continue;
      return bad();
    }
    if(storageSkus.has(sku)||!natural(row.quantity))return bad();
    const total=totals.get(full)??{qty:0,gross:zero()};
    total.qty+=row.quantity;
    if(!natural(total.qty))return bad();
    add(total.gross,decimal(row.grossAmount as number));
    totals.set(full,total);
  }
  if(totals.size>14)return bad();
  let sum=0;
  for(const [full,total] of totals){
    const repo=await gh(call,token,'/repos/'+full);
    if(typeof repo.full_name!=='string'||repo.full_name.toLowerCase()!==full||
      !['public','private'].includes(String(repo.visibility))||repo.private!==(repo.visibility==='private'))return bad();
    if(repo.private){sum+=total.qty;add(compute,total.gross);}
  }
  if(!natural(sum))return bad();
  return {private_minutes:sum,compute_used_usd:completeCompute?toUsd(compute):null};
}

// Monthly shared compute allowance for the two documented personal plans.
// https://docs.github.com/en/billing/reference/product-usage-included (2026-12-25 ICT)
const includedUSD={free:12,pro:18} as const;
async function planAllowance(call:Call,token:string|undefined):Promise<12|18>{
  const user=await gh(call,token,'/user');
  if(typeof user.login!=='string'||user.login.toLowerCase()!==GITHUB_OWNER||
    !obj(user.plan)||typeof user.plan.name!=='string')return bad();
  const plan=user.plan.name.toLowerCase();
  if(plan!=='free'&&plan!=='pro')return bad();
  return includedUSD[plan];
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
    if(res.status!==200||b?.success!==true||!Array.isArray(b.result)||b.result.length>100)return bad();
    // R2 omits result_info on the final page. A full page without an explicit
    // terminator is ambiguous: never publish a newest-so-far receipt.
    if(Object.hasOwn(b,'result_info')
      ? !obj(info)||typeof info.is_truncated!=='boolean'||(info.delimited!==undefined&&(!Array.isArray(info.delimited)||info.delimited.length>0))
      : b.result.length===100)return bad();
    for(const item of b.result){
      if(!obj(item)||typeof item.key!=='string'||!item.key.startsWith('recent/'))return bad();
      if(!RECENT.test(item.key))continue;
      newest=Math.max(newest??0,stamp(item.last_modified,now));
    }
    if(!info?.is_truncated)return newest;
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
    try{return await hourlyEvidence(cache,'https://infra.hypercoding.dev/__infra-cache/services-v3/'+key,now,x=>{
      if(!obj(x)||Object.keys(x).length!==2||!natural(x.at)||x.at>now||now-x.at>=FRESH_SECONDS||!valid(x.v))return bad();
      return {at:x.at,v:x.v as T};
    },async()=>{try{return {at:now,v:await load()};}catch{return fallback;}},1024,e=>partial(e.v)?RETRY_SECONDS:FRESH_SECONDS);}
    catch{return fallback;}
  }
  const [a,c,b,p]=await Promise.all([
    part<Usage>('usage/'+month,noUsage(),x=>obj(x)&&Object.keys(x).length===2&&
      (x.private_minutes===null||natural(x.private_minutes))&&
      (x.compute_used_usd===null||(x.private_minutes!==null&&typeof x.compute_used_usd==='number'&&
        Number.isFinite(x.compute_used_usd)&&x.compute_used_usd>=0&&toUsd(decimal(x.compute_used_usd))===x.compute_used_usd)),
      v=>v.private_minutes===null||v.compute_used_usd===null,()=>usage(call,env.GH_READ_TOKEN,month)),
    part<CI>('ci',noCI(),x=>obj(x)&&Object.keys(x).length===2&&
      [null,'success','failure','running'].includes(x.state as State)&&
      (x.finished_unix===null||(x.state!==null&&x.state!=='running'&&natural(x.finished_unix)&&x.finished_unix>0&&x.finished_unix<=now)),
      v=>v.finished_unix===null,()=>ci(call,env.GH_READ_TOKEN,now)),
    part<number|null>('backup',null,x=>x===null||natural(x)&&x>0&&x<=now,v=>v===null,()=>backup(call,env.CF_READ_TOKEN,now)),
    part<12|18|null>('plan',null,x=>x===null||x===12||x===18,v=>v===null,()=>planAllowance(call,env.GH_READ_TOKEN))
  ]);
  // The plan and usage are independent evidence. A plan-derived allowance
  // and usage-derived gross compute estimate are not GitHub's remaining balance.
  return {observed_unix:Math.min(a.at,b.at,c.at,p.at),actions:{...(period(clock())===month?a.v:noUsage()),compute_included_usd:p.v},
    ci:c.v,backup:{last_success_unix:b.v},expiries:expiryDates};
}
