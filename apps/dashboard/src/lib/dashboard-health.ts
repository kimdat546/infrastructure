import {reading,type Reading,type Sample,type Host} from './machine.ts';
import type {Snapshot} from './private-api';
export const roster=['mac','thinkpad-e480','vps'] as const;
export const names:Record<Host,string>={mac:'Mac','thinkpad-e480':'ThinkPad E480',vps:'VPS'};

/** Latest signed sample only: these are dashboard warnings, not placement or execution policy. */
export function machineSignals(r:Reading,now:number){
  const missing:string[]=[];
  function used(pair:[number,number]|null,name:string){
    if(!pair){missing.push(name);return false;}
    return BigInt(pair[0]-pair[1])*100n>=BigInt(pair[0])*85n;
  }
  const ram=used(r.memory_bytes,'RAM'),disk=used(r.root_bytes,'Root disk');
  let pressure:string|null=null,thermal:string|null=null,note:string|null=null;
  const fullStall=r.node!=='mac'&&(r.psi_bp?.memory?.slice(3).some(bp=>bp>0)??false);
  if(r.node==='mac'){
    if(!r.mem_pressure)missing.push('Memory pressure');
    else if(r.mem_pressure!=='normal')pressure='Memory pressure: '+r.mem_pressure;
    if(!r.thermal)missing.push('Thermal state');
    else if(r.thermal==='serious'||r.thermal==='critical')thermal='Thermal state: '+r.thermal;
  }else{
    const m=r.psi_bp?.memory;
    if(!m)missing.push('Memory pressure');
    else if(m[1]>=1000||fullStall){
      const reasons=[];
      if(m[1]>=1000)reasons.push('some avg60 '+(m[1]/100)+'%');
      if(fullStall)reasons.push('full stall observed');
      pressure='Memory pressure: '+reasons.join(' · ');
    }
    if(r.temp_dc===null){
      if(r.node==='vps')note='VPS does not expose a temperature sensor; no reading is expected.';
      else missing.push('Temperature');
    }else if(r.temp_dc>=800)thermal='Temperature: '+(r.temp_dc/10)+' °C';
  }
  const limited=r.node==='mac'&&r.cpu_limit_pct!==null&&r.cpu_limit_pct<100;
  return {stale:now-r.observed>900,ram,disk,pressure,thermal,limited,fullStall,missing,note};
}
export function machineFlags(sample:Sample|undefined,now:number){
  const issues:string[]=[];
  if(!sample||sample.observed>now)return {issues,missing:[sample?'Sample time ahead of clock':'No sample'],note:null};
  const h=machineSignals(reading(sample),now);
  if(h.stale)issues.push('No recent sample (>15 min)');
  if(h.ram)issues.push('RAM used ≥85%');
  if(h.disk)issues.push('Root disk used ≥85%');
  if(h.pressure)issues.push(h.pressure);
  if(h.thermal)issues.push(h.thermal);
  if(h.limited)issues.push('CPU speed limited');
  return {issues,missing:h.missing,note:h.note};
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
