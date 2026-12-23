// Supplemental reads use the existing Cache API but never the Overview's seven-day
// stale fallback. Only validated, projected panel data is written, including Unknown.
import {FRESH_SECONDS,type CacheLike} from './live';

const pending=new Map<string,Promise<unknown>>();
export async function hourlyEvidence<T>(cache:CacheLike,key:string,now:number,decode:(input:unknown)=>T,
  load:()=>Promise<T>,maxBytes=16_384,ttl:(value:T)=>number=()=>FRESH_SECONDS):Promise<T>{
  const existing=pending.get(key);
  if(existing)return existing as Promise<T>;
  const work=(async()=>{
    try{
      const hit=await cache.match(key);
      if(hit?.ok){
        const raw=await hit.text();
        if(raw.length<=maxBytes&&new TextEncoder().encode(raw).length<=maxBytes){
          const c=JSON.parse(raw);
          if(Number.isSafeInteger(c.at)&&c.at<=now&&now-c.at<FRESH_SECONDS){
            const value=decode(c.value);
            if(now-c.at<ttl(value))return value;
          }
        }
      }
    }catch{ /* Cache miss or invalid data: never serve it. */ }
    const value=decode(await load());
    try{
      const raw=JSON.stringify({at:now,value});
      if(raw.length<=maxBytes&&new TextEncoder().encode(raw).length<=maxBytes)
        await cache.put(key,new Response(raw,{headers:{
          'content-type':'application/json','cache-control':'max-age='+Math.min(ttl(value),FRESH_SECONDS)}}));
    }catch{ /* A failed cache write does not invalidate a successful bounded read. */ }
    return value;
  })();
  pending.set(key,work);
  try{return await work;}finally{pending.delete(key);}
}
