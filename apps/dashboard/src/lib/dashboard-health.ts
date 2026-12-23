import {reading,type Sample,type Host} from './machine.ts';
import type {Snapshot} from './private-api';
export const roster=['mac','thinkpad-e480','vps'] as const;
export const names:Record<Host,string>={mac:'Mac','thinkpad-e480':'ThinkPad E480',vps:'VPS'};
export function machineFlags(sample:Sample|undefined,now:number){
  const issues:string[]=[],missing:string[]=[];
  if(!sample||sample.observed>now)return {issues,missing:[sample?'Sample time ahead of clock':'No sample']};
  const r=reading(sample);
  if(now-r.observed>900)issues.push('No recent sample (>15 min)');
  for(const [name,pair] of [['RAM',r.memory_bytes],['Root disk',r.root_bytes]] as const){
    if(!pair)missing.push(name);
    else if(BigInt(pair[0]-pair[1])*100n>=BigInt(pair[0])*85n)issues.push(name+' used ≥85%');
  }
  if(r.node==='mac'){
    if(!r.mem_pressure)missing.push('Memory pressure');
    else if(r.mem_pressure!=='normal')issues.push('Memory pressure: '+r.mem_pressure);
    if(!r.thermal)missing.push('Thermal state');
    else if(r.thermal!=='nominal')issues.push('Thermal state: '+r.thermal);
    if(r.cpu_limit_pct!==null&&r.cpu_limit_pct<100)issues.push('CPU speed limited');
  }else{
    for(const [name,key,limit] of [['Memory','memory',100],['I/O','io',500]] as const){
      const bp=r.psi_bp?.[key]?.[1];
      if(bp===undefined)missing.push(name+' pressure');
      else if(bp>=limit)issues.push(name+' pressure: '+(bp/100)+'% stalled (60 s)');
    }
    if(r.temp_dc===null)missing.push('Temperature');
    else if(r.temp_dc>=800)issues.push('Temperature: '+(r.temp_dc/10)+' °C');
  }
  return {issues,missing};
}
export function workersFlags(s:Snapshot,now:number){
  const issues:string[]=[],missing:string[]=[];
  if(!('traffic' in s)||s.stale||s.traffic.start!==now-now%86400||s.traffic.end>now)
    return {issues,missing:['Current UTC day’s Workers usage and errors']};
  if(s.traffic.account.errors>0)issues.push(s.traffic.account.errors+' Worker errors at collection');
  if(!('reference' in s)||s.reference.window_closed||s.reference.reset_unix<=now)missing.push('Daily Workers reference');
  else if(s.traffic.account.requests*100>=70*s.reference.daily_requests)issues.push('Workers usage ≥70% of daily reference');
  return {issues,missing};
}
