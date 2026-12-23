import {hosts,type Host} from './machine.ts';
export type Metric='CPU'|'RAM'|'Disk'|'Temperature';
export const metrics:Metric[]=['CPU','RAM','Disk','Temperature'];
const keys=['cpu_bp','memory_used','memory_total','root_used','root_total','rx_bps','tx_bps','load1_x100','swap_used','swap_total','psi_cpu_bp','psi_memory_bp','psi_memory_full_bp','psi_io_bp','temp_dc_max','mem_pressure_max','thermal_max','cpu_limit_min'] as const;
type Key=typeof keys[number];
export type Hour={node:Host;hour:number;samples:number}&Record<Key,number|null>;
const shape=['node','hour','samples',...keys].sort().join(',');
export function history(input:unknown,now:number):Hour[]|null{
  if(input===null)return null;
  if(!Array.isArray(input)||input.length>3*169)throw Error('Invalid history');
  const last=now-now%3600,seen=new Set<string>();
  for(const r of input){
    if(!r||typeof r!=='object'||Object.keys(r).sort().join(',')!==shape||!hosts.includes(r.node)||
       !Number.isSafeInteger(r.hour)||r.hour%3600!==0||r.hour<last-168*3600||r.hour>last||
       !Number.isSafeInteger(r.samples)||r.samples<1||r.samples>60)throw Error('Invalid hour');
    const k=r.node+':'+r.hour;if(seen.has(k))throw Error('Duplicate hour');seen.add(k);
    for(const field of keys){
      const n=r[field];
      const hi=field.endsWith('_bp')?10000:field==='temp_dc_max'?1500:field==='mem_pressure_max'?2:field==='thermal_max'?3:field==='cpu_limit_min'?100:Number.MAX_SAFE_INTEGER;
      if(n!==null&&(!Number.isSafeInteger(n)||n<(field==='temp_dc_max'?-400:0)||n>hi))throw Error('Invalid metric');
    }
    for(const [u,t] of [['memory_used','memory_total'],['root_used','root_total']] as const){
      if((r[u]===null)!==(r[t]===null)||(r[t]!==null&&(r[t]<=0||r[u]>r[t])))throw Error('Invalid capacity');
    }
  }
  return input;
}
export function hours(rows:Hour[],id:Host,metric:Metric,n:24|168,now:number){
  const map=new Map(rows.filter(r=>r.node===id).map(r=>[r.hour,r]));
  return Array.from({length:n},(_,i)=>{
    const hour=now-now%3600-(n-1-i)*3600,row=map.get(hour);
    let v:number|null=null;
    if(row){
      if(metric==='CPU'&&row.cpu_bp!==null)v=row.cpu_bp/100;
      if(metric==='RAM'&&row.memory_total!==null&&row.memory_used!==null)v=100*row.memory_used/row.memory_total;
      if(metric==='Disk'&&row.root_total!==null&&row.root_used!==null)v=100*row.root_used/row.root_total;
      if(metric==='Temperature'&&row.temp_dc_max!==null)v=row.temp_dc_max/10;
    }
    return {hour,value:v};
  });
}
