import {privateView,type BillingView} from './github-billing.ts';
import {decode,type Snapshot} from './private-api.ts';
import {audit,type Audit} from './audit.ts';
import {history,type Hour} from './machine-history.ts';
import {devices,type Sample} from './machine.ts';

export type Services={
  observed_unix:number;
  actions:{private_minutes:number|null;compute_used_usd:number|null;compute_included_usd:number|null};
  ci:{state:'success'|'failure'|'running'|null;finished_unix:number|null};
  backup:{last_success_unix:number|null};
  expiries:{id:string;date:string}[];
};
function exact(v:unknown,keys:string[]):v is Record<string,unknown>{
  return !!v&&typeof v==='object'&&!Array.isArray(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.hasOwn(v,k));
}
const integer=(n:unknown,max:number)=>typeof n==='number'&&Number.isSafeInteger(n)&&n>=0&&n<=max;
function date(v:unknown):v is string {
  if(typeof v!=='string'||!/^\d{4}-\d{2}-\d{2}$/.test(v))return false;
  const t=Date.parse(v+'T00:00:00Z');return Number.isFinite(t)&&new Date(t).toISOString().slice(0,10)===v;
}
export function decodeServices(v:unknown,now:number):Services{
  if(!exact(v,['observed_unix','actions','ci','backup','expiries'])
    ||!integer(v.observed_unix,now+60)||Number(v.observed_unix)<1700000000)throw Error('Invalid services');
  const timestamp=(n:unknown)=>n===null||(integer(n,now+60)&&Number(n)>=1700000000);
  const a=v.actions,c=v.ci,b=v.backup;
  const amount=(n:unknown)=>n===null||typeof n==='number'&&Number.isFinite(n)&&n>=0&&n<=Number.MAX_SAFE_INTEGER;
  if(!exact(a,['private_minutes','compute_used_usd','compute_included_usd'])||
    ![a.private_minutes,a.compute_used_usd,a.compute_included_usd].every(amount)||
    !exact(c,['state','finished_unix'])||![null,'success','failure','running'].includes(c.state as never)||!timestamp(c.finished_unix)||
    !exact(b,['last_success_unix'])||!timestamp(b.last_success_unix)||
    !Array.isArray(v.expiries)||v.expiries.length>64)throw Error('Invalid services');
  const seen=new Set();
  for(const e of v.expiries){
    if(!exact(e,['id','date'])||typeof e.id!=='string'||!['hosting','vps'].includes(e.id)||seen.has(e.id)||!date(e.date))throw Error('Invalid expiry');
    seen.add(e.id);
  }
  return v as Services;
}
export type OverviewData={
  status:'loading'|'ready'|'offline'|'denied'|'error';
  pending:boolean;
  billingRecheckPending:boolean;
  snapshot:Snapshot|null;
  billing:BillingView;
  machines:Sample[]|null;
  services:Services|null;
  events:Audit[]|null;
  history:Hour[]|null;
  lastRead:number|null;
};
export function initialOverviewData():OverviewData{
  return {status:'loading',pending:true,billingRecheckPending:false,snapshot:null,billing:{state:'not_connected'},machines:null,services:null,events:null,history:null,lastRead:null};
}
export const REFRESH_MS=300_000,STALE_MS=3_600_000,RECHECK_MS=30_000;
class AccessDenied extends Error{}
async function boundedJson(r:Response,max:number){
  if(!r.ok||r.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='application/json'||
    !r.body||Number(r.headers.get('content-length'))>max)throw Error('Invalid response');
  const reader=r.body.getReader(),decoder=new TextDecoder('utf-8',{fatal:true});
  let size=0,text='';
  try{
    for(;;){
      const {done,value}=await reader.read();if(done)break;
      size+=value.byteLength;if(size>max)throw Error('Too large');
      text+=decoder.decode(value,{stream:true});
    }
    return JSON.parse(text+decoder.decode());
  }catch(e){void reader.cancel().catch(()=>{});throw e;}
  finally{reader.releaseLock();}
}
export function createOverviewData(publish:(v:OverviewData)=>void,opts:{
  detail?:boolean;fetcher?:typeof fetch;clock?:()=>number;visible?:()=>boolean;
}={}){
  let state=initialOverviewData();
  const now=opts.clock??Date.now,visible=opts.visible??(()=>document.visibilityState==='visible');
  const send=(delta:Partial<OverviewData>)=>{state={...state,...delta};publish(state);};
  let active=false,request:AbortController|null=null,interval:ReturnType<typeof setInterval>|undefined,
    staleTimer:ReturnType<typeof setTimeout>|undefined,expiry:ReturnType<typeof setTimeout>|undefined,
    lastAttempt:number|null=null,staleMarker:number|null=null,recheckAt:number|null=null,billingNeedsRefresh=false;
  const purge=()=>{clearTimeout(expiry);clearTimeout(staleTimer);recheckAt=null;staleMarker=null;billingNeedsRefresh=false;request?.abort();request=null;send({...initialOverviewData(),status:'denied',pending:false});};
  // Billing evidence has a deliberately short, month-bounded receipt. Its
  // expiry is not evidence that the owner's Access login itself expired.
  const usableBilling=(billing:BillingView):BillingView=>
    billing.state==='ready'&&(now()>=billing.expiresAt||billing.summary.period!==new Date(now()).toISOString().slice(0,7))
      ?{state:'unavailable'}:billing;
  const checkExpiry=()=>{
    const billing=usableBilling(state.billing);
    if(billing===state.billing)return false;
    clearTimeout(expiry);billingNeedsRefresh=true;send({billing});return true;
  };
  function scheduleExpiry(){
    clearTimeout(expiry);checkExpiry();
    if(state.billing.state==='ready'){
      const d=new Date(now()),nextMonth=Date.UTC(d.getUTCFullYear(),d.getUTCMonth()+1,1);
      expiry=setTimeout(()=>{if(checkExpiry()&&visible())void refresh();},Math.max(0,Math.min(state.billing.expiresAt,nextMonth)-now()));
    }
  }
  // Manual redirect distinguishes expired Access from actual transport failure;
  // do not follow login redirects or retain evidence past an explicit denial.
  const fetcher:typeof fetch=async(input,init)=>{
    const r=await (opts.fetcher??fetch)(input,{...init,redirect:'manual'});
    if(r.type==='opaqueredirect'||r.redirected||r.status===401||r.status===403||[301,302,303,307,308].includes(r.status))throw new AccessDenied();
    return r;
  };
  async function readExtra(path:string,signal:AbortSignal){
    return boundedJson(await fetcher('/api/v1/'+path,{credentials:'same-origin',cache:'no-store',signal}),
      path==='machine-history'?512*1024:8192);
  }
  async function refresh(){
    if(!active||!visible()||request||state.status==='denied')return;
    checkExpiry();billingNeedsRefresh=false;lastAttempt=now();
    const c=new AbortController();request=c;
    send({pending:true,status:state.lastRead===null?'loading':state.status});
    const timeout=setTimeout(()=>c.abort(),40_000);
    const unix=()=>Math.floor(now()/1000);
    const guarded=<T>(p:Promise<T>):Promise<T>=>p.catch(e=>{
      if(e instanceof AccessDenied||e instanceof Error&&e.message==='Access denied'){if(request===c)purge();}
      throw e;
    });
    const work=[
      privateView(true,c.signal,decode,fetcher,now),
      readExtra('machines',c.signal).then(d=>devices(d,unix())),
      readExtra('services',c.signal).then(d=>decodeServices(d,unix())),
      readExtra('audit',c.signal).then(d=>{
        if(d===null)return null;
        if(!Array.isArray(d)||d.length>20)throw Error('Invalid audit');
        return d.map(x=>audit(x,unix()));
      }),
      opts.detail?readExtra('machine-history',c.signal).then(d=>history(d,unix())):Promise.resolve(null)
    ] as const;
    try{
      const results=await Promise.allSettled([guarded(work[0]),guarded(work[1]),guarded(work[2]),guarded(work[3]),guarded(work[4])] as const);
      if(!active||request!==c)return;
      const [main,machines,services,events,trend]=results;
      const network=results.some(r=>r.status==='rejected'&&r.reason instanceof TypeError)||c.signal.aborted;
      const retain=(r:PromiseSettledResult<unknown>)=>r.status==='rejected'&&(r.reason instanceof TypeError||c.signal.aborted&&r.reason instanceof DOMException&&r.reason.name==='AbortError');
      const value=<T>(r:PromiseSettledResult<T>,old:T):T=>r.status==='fulfilled'?r.value:retain(r)?old:null as T;
      const snapshot=main.status==='fulfilled'?main.value.snapshot:retain(main)?state.snapshot:null;
      const billing=main.status==='fulfilled'?main.value.billing:retain(main)?state.billing:{state:'not_connected'} as const;
      if(main.status==='fulfilled'&&snapshot&&'observed_unix' in snapshot&&now()-snapshot.observed_unix*1000>STALE_MS&&staleMarker!==snapshot.observed_unix){
        staleMarker=snapshot.observed_unix;clearTimeout(staleTimer);recheckAt=now()+RECHECK_MS;armStale();
      }
      send({status:network?'offline':main.status==='fulfilled'?'ready':'error',pending:false,billingRecheckPending:recheckAt!==null,snapshot,billing:usableBilling(billing),
        machines:value(machines,state.machines),services:value(services,state.services),events:value(events,state.events),history:value(trend,state.history),
        lastRead:results.some(r=>r.status==='fulfilled'&&r.value!==null)?now():state.lastRead});
      if(state.billing.state==='ready')billingNeedsRefresh=false;
      scheduleExpiry();
    }finally{clearTimeout(timeout);if(request===c)request=null;}
  }
  function armStale(){
    clearTimeout(staleTimer);
    if(recheckAt!==null&&visible())staleTimer=setTimeout(()=>{
      if(visible()){recheckAt=null;void refresh();}
    },Math.max(0,recheckAt-now()));
  }
  function stopInterval(){clearInterval(interval);interval=undefined;}
  function visibility(){
    const billingExpired=checkExpiry();stopInterval();clearTimeout(staleTimer);
    if(!visible())return;
    if(billingExpired||billingNeedsRefresh||recheckAt!==null&&now()>=recheckAt||lastAttempt===null||now()-(state.lastRead??lastAttempt)>=REFRESH_MS){recheckAt=null;void refresh();}
    else armStale();
    interval=setInterval(()=>void refresh(),REFRESH_MS);
  }
  function restored(e:PageTransitionEvent){if(e.persisted){send({...initialOverviewData()});lastAttempt=null;visibility();}else if(checkExpiry()&&visible())void refresh();}
  function hidden(){request?.abort();request=null;clearTimeout(expiry);clearTimeout(staleTimer);stopInterval();send(initialOverviewData());lastAttempt=null;staleMarker=null;recheckAt=null;billingNeedsRefresh=false;}
  function online(){if(visible()&&state.status!=='denied')void refresh();}
  function offline(){if(state.status!=='denied')send({status:'offline'});}
  function expired(e:MessageEvent){if(e.data?.type==='access-session-expired')purge();}
  function start(){
    active=true;publish(state);visibility();
    document.addEventListener('visibilitychange',visibility);
    window.addEventListener('pageshow',restored);window.addEventListener('pagehide',hidden);
    window.addEventListener('online',online);window.addEventListener('offline',offline);
    navigator.serviceWorker?.addEventListener('message',expired);
    return ()=>{
      active=false;request?.abort();request=null;stopInterval();clearTimeout(staleTimer);clearTimeout(expiry);
      document.removeEventListener('visibilitychange',visibility);
      window.removeEventListener('pageshow',restored);window.removeEventListener('pagehide',hidden);
      window.removeEventListener('online',online);window.removeEventListener('offline',offline);
      navigator.serviceWorker?.removeEventListener('message',expired);
    };
  }
  return {start,refresh};
}
