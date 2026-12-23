// One read only for the authenticated FinOps negotiation. The transport never
// parses provider JSON: decimal lexemes reach the existing Rust verifier intact.
import {FRESH_SECONDS,GITHUB_OWNER,type CacheLike,type LiveEnv} from './live';
import {hourlyEvidence} from './hourly-evidence';
import {billingView,isBillingReason,type BillingReason,type MonthlySummary} from '../dashboard/src/lib/github-billing';

const bodyLimit=1<<20, projectionLimit=512*1024;
type Project=(body:Uint8Array,account:string,token:string,at:string)=>unknown;
type Result={reason:BillingReason}|{summary:MonthlySummary};
type Fetcher=(url:string,init:RequestInit)=>Promise<Response>;
const fail=(reason:BillingReason):Result=>({reason});
const ttl=(v:Result)=>'reason' in v && ['invalid_summary','timeout','provider_unavailable'].includes(v.reason)
  ?300:FRESH_SECONDS;
export const monthlyKey=(period:string)=>'https://infra.hypercoding.dev/__infra-cache/github-usage/v2/'+period;

export function wasmProject(module:WebAssembly.Module):Project {
  return (body,account,token,at)=>{
    const api=new WebAssembly.Instance(module).exports as unknown as {
      memory:WebAssembly.Memory;billing_input(len:number):number;billing_project():bigint};
    const prefix=new TextEncoder().encode(account+'\n'+token+'\n'+at+'\n');
    const start=api.billing_input(prefix.length+body.length);
    if(!start)return null;
    const target=new Uint8Array(api.memory.buffer,start,prefix.length+body.length);
    target.set(prefix);target.set(body,prefix.length);
    const out=api.billing_project(), len=Number(out&0xffffffffn);
    if(!len||len>=projectionLimit-256)return null;
    const bytes=new Uint8Array(api.memory.buffer,Number(out>>32n),len);
    return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
  };
}

export async function monthlyRead(env:LiveEnv,cache:CacheLike,project:Project,
  fetcher:Fetcher=fetch,clock:()=>number=Date.now):Promise<Result>{
  const token=env.GH_READ_TOKEN??'', start=clock(), date=new Date(start);
  const period=date.toISOString().slice(0,7), account=GITHUB_OWNER;
  if(!token || !/^[a-zA-Z0-9_.-]{1,4096}$/.test(token))return fail('not_configured');
  // Only checked DTOs or fixed codes may enter/leave the section cache. No raw
  // responses, headers or repository fields. Never serve the last good month.
  function decode(value:unknown):Result {
    if(!value||typeof value!=='object'||Array.isArray(value)||Object.keys(value).length!==1)throw Error();
    if('reason' in value && isBillingReason(value.reason))return {reason:value.reason};
    if(!('summary' in value))throw Error();
    const now=clock();
    const checked=billingView({expected_account:account,expected_period:period,
      expires_at_unix:Math.floor(now/1000)+60,verified_monthly_summary:value.summary},now);
    if(checked.state!=='ready' || checked.summary.collected_at.slice(0,7)!==period ||
        now-Date.parse(checked.summary.collected_at)>=3_600_000)throw Error();
    return {summary:checked.summary};
  }
  async function load():Promise<Result>{
    const url='https://api.github.com/users/'+account+'/settings/billing/usage/summary?year='+
      date.getUTCFullYear()+'&month='+(date.getUTCMonth()+1);
    const ctl=new AbortController(),abort=()=>ctl.abort();
    const headersDeadline=setTimeout(abort,5000),deadline=setTimeout(abort,10_000);
    try{
      const r=await fetcher(url,{method:'GET',redirect:'manual',cache:'no-store',signal:ctl.signal,
        headers:{accept:'application/vnd.github+json',authorization:'Bearer '+token,
          'x-github-api-version':'2022-11-28','user-agent':'infra-dashboard-worker'}});
      clearTimeout(headersDeadline);
      const skip=(reason:BillingReason)=>{void r.body?.cancel().catch(()=>{});return fail(reason);};
      if(ctl.signal.aborted)return skip('timeout');
      if(r.status===401||r.status===403)return skip('denied');
      if(r.status!==200||r.redirected)return skip('provider_unavailable');
      if(!r.body||Number(r.headers.get('content-length'))>bodyLimit||r.headers.get('link')?.trim())return skip('invalid_summary');
      const reader=r.body.getReader(),bytes=new Uint8Array(bodyLimit);
      let n=0;
      try {
        for(;;){
          const {value,done}=await reader.read();if(done)break;
          if(value.byteLength>bodyLimit-n){void reader.cancel().catch(()=>{});return fail('invalid_summary');}
          bytes.set(value,n);n+=value.byteLength;
        }
      }finally{reader.releaseLock();}
      if(ctl.signal.aborted)return fail('timeout');
      const at=new Date(clock()).toISOString();
      if(at.slice(0,7)!==period)return fail('month_changed');
      try{return decode({summary:project(bytes.subarray(0,n),account,token,at)});}
      catch{return fail('invalid_summary');}
    }catch{return fail(ctl.signal.aborted?'timeout':'provider_unavailable');}
    finally{clearTimeout(headersDeadline);clearTimeout(deadline);}
  }
  try{
    const result=await hourlyEvidence(cache,monthlyKey(period),Math.floor(start/1000),decode,load,projectionLimit,ttl);
    return new Date(clock()).toISOString().slice(0,7)===period?result:fail('month_changed');
  }catch{return fail('provider_unavailable');}
}
