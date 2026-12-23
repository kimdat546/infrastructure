// Fixed source and fixed query supplied by the release bundle; no user inputs.
import {boundedClient,LiveError,readAccountId,REFRESH_BUDGET_MS,type CacheLike} from './live';
import {hourlyEvidence} from './hourly-evidence';
import {decodeStorage,type StorageDay,type StorageView} from '../dashboard/src/lib/storage-evidence';

const DAY=86400;
const iso=(s:number)=>new Date(s*1000).toISOString();
const day=(s:number)=>iso(s).slice(0,10);
const unknown=(reason:Extract<StorageView,{status:'unknown'}>['reason']):StorageView=>({status:'unknown',reason});
export const storageKey=(midnight:number)=>'https://infra.hypercoding.dev/__infra-cache/storage-v1/'+midnight;
export async function storageEvidence(cache:CacheLike,token:string|undefined,query:string,fetcher:typeof fetch,now:number){
  if(!token)return unknown('token_missing');
  const until=now-now%DAY,from=until-7*DAY;
  return hourlyEvidence<StorageView>(cache,storageKey(until),now,x=>decodeStorage(x,now),async()=>{
    try{
      const call=boundedClient(fetcher,Date.now()+REFRESH_BUDGET_MS);
      const account=await readAccountId(call,token);
      const r=await call('https://api.cloudflare.com/client/v4/graphql',{method:'POST',
        headers:{authorization:'Bearer '+token,'content-type':'application/json',accept:'application/json'},
        body:JSON.stringify({query,variables:{account,from:iso(from),to:iso(until),first:day(from),last:day(until-DAY)}})
      },'cloudflare:storage');
      if(r.status===401||r.status===403)return unknown('denied');
      if(r.status!==200)return unknown('unavailable');
      const errors=r.body?.errors;
      if(errors!=null&&(!Array.isArray(errors)||errors.length)){
        if(Array.isArray(errors)&&errors.some(e=>['authz','UNAUTHENTICATED','FORBIDDEN'].includes(e?.extensions?.code)))
          return unknown('denied');
        return unknown('invalid_response');
      }
      const a=r.body?.data?.viewer?.accounts;
      if(!Array.isArray(a)||a.length!==1||a[0]?.accountTag!==account)return unknown('invalid_response');
      const dates=Array.from({length:7},(_,i)=>day(from+i*DAY));
      const groups=(rows:unknown,keys:string[])=>{
        if(!Array.isArray(rows)||rows.length>7)throw Error();
        const out=new Map<string,number[]>();
        for(const row of rows){
          const label=row?.dimensions?.date;
          if(!dates.includes(label)||out.has(label))throw Error();
          const values=keys.map(k=>row?.sum?.[k]);
          if(!values.every(n=>Number.isSafeInteger(n)&&n>=0&&n<=1e14))throw Error();
          out.set(label,values);
        }
        return out;
      };
      const d1=groups(a[0].d1,['rowsRead','rowsWritten']),r2=groups(a[0].r2,['requests']);
      if(d1.size!==7||r2.size!==7)return unknown('incomplete_days');
      const days:StorageDay[]=dates.map((label,i)=>{
        const [read,written]=d1.get(label)!;
        return [from+i*DAY,read,written,r2.get(label)![0]];
      });
      return {status:'observed',days};
    }catch(e){
      if(e instanceof LiveError){
        if(/^cloudflare:accounts:(401|403)$/.test(e.code))return unknown('denied');
        return unknown(/:(?:json|body|scope|200)$/.test(e.code)?'invalid_response':'unavailable');
      }
      return unknown('invalid_response');
    }
  });
}
