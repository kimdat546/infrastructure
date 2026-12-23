import {expect,test} from '@playwright/test';
import {hours,history,type Hour} from '../src/lib/machine-history';
import {machineFlags,machineSignals,workersFlags} from '../src/lib/dashboard-health';
import {ict,age} from '../src/lib/dashboard-time';
import type {SampleV2} from '../src/lib/machine';
import type {Compared} from '../src/lib/private-api';

const now=1800000000;
const mac:SampleV2={schema:2,node:'mac',observed:now-900,uptime_s:30000,cpu_bp:400,root_bytes:[100,16],memory_bytes:[100,16],
  load_x100:null,swap_bytes:null,psi_bp:null,temp_dc:null,mem_pressure:'normal',thermal:'nominal',cpu_limit_pct:null,network_bps:null};
test('attention boundaries use measured values; absent signals stay unknown',()=>{
  expect(machineFlags(mac,now)).toEqual({issues:[],missing:[],note:null});
  expect(machineFlags({...mac,observed:now-901,memory_bytes:[100,15],root_bytes:[100,14],thermal:'serious',mem_pressure:'warn'},now).issues).toHaveLength(5);
  expect(machineFlags({...mac,observed:now+1},now).missing).toHaveLength(1);
  expect(machineFlags(undefined,now).missing).toHaveLength(1);
  expect(machineFlags({...mac,node:'vps',temp_dc:800,mem_pressure:null,thermal:null,memory_bytes:null},now)).toEqual({issues:['Temperature: 80 °C'],missing:['RAM','Memory pressure'],note:null});
  const day=now-now%86400;
  const snap={schema_version:6,stale:false,traffic:{start:day,end:now,account:{requests:70000,errors:2}},reference:{daily_requests:100000,reset_unix:day+86400,window_closed:false}} as Compared;
  expect(workersFlags(snap,now).issues).toHaveLength(2);
  expect(workersFlags({...snap,stale:true},now).missing.length).toBeGreaterThan(0);
  expect(workersFlags(snap,day+86400).issues).toHaveLength(0);
  expect(ict(now)).toContain('15:00 ICT');expect(age(now-900,now)).toBe('15m ago');
});
test('machine snapshot alerts follow the telemetry runbook; optional readings never create alerts',()=>{
  const linux:SampleV2={...mac,node:'thinkpad-e480',thermal:null,mem_pressure:null,temp_dc:799};
  const sample=(some:number,full10=0,full60=0,full300=0):SampleV2=>({...linux,
    psi_bp:{cpu:null,memory:[9999,some,9999,full10,full60,full300],io:[10000,10000,10000,10000,10000,10000]}});
  expect(machineFlags(sample(999),now)).toEqual({issues:[],missing:[],note:null});
  expect(machineFlags(sample(1000),now).issues).toEqual(['Memory pressure: some avg60 10%']);
  for(const row of [sample(0,1),sample(0,0,1),sample(0,0,0,1)]){
    expect(machineFlags(row,now).issues).toEqual(['Memory pressure: full stall observed']);
    expect(machineSignals(row,now).fullStall).toBe(true);
  }
  expect(machineFlags({...sample(0),psi_bp:{cpu:null,memory:[0,0,0,0,0,0],io:null}},now).missing).toEqual([]);
  expect(machineFlags({...sample(0),temp_dc:800},now).issues).toEqual(['Temperature: 80 °C']);
  expect(machineFlags({...sample(0),temp_dc:null},now).missing).toEqual(['Temperature']);
  const vps=machineFlags({...sample(0),node:'vps',temp_dc:null},now);
  expect(vps.issues).toEqual([]);expect(vps.missing).toEqual([]);expect(vps.note).toContain('no reading is expected');
  expect(machineFlags({...mac,thermal:'fair'},now).issues).toEqual([]);
  for(const thermal of ['serious','critical'] as const)expect(machineFlags({...mac,thermal},now).issues).toEqual(['Thermal state: '+thermal]);
  expect(machineFlags({...mac,thermal:null},now).missing).toEqual(['Thermal state']);
});
test('history validates finite integral source and preserves holes, real zero and null',()=>{
  const row:Hour={hour:now,node:'mac',samples:4,cpu_bp:0,memory_total:100,memory_used:75,root_total:40,root_used:10,
    temp_dc_max:null,rx_bps:null,tx_bps:null,load1_x100:null,swap_used:null,swap_total:null,psi_cpu_bp:null,psi_memory_bp:null,
    psi_memory_full_bp:null,psi_io_bp:null,mem_pressure_max:null,thermal_max:null,cpu_limit_min:null};
  const rows=history([row,{...row,hour:now-7200,cpu_bp:1250,temp_dc_max:-20}],now)!;
  expect(hours(rows,'mac','CPU',24,now).slice(-3).map(p=>p.value)).toEqual([12.5,null,0]);
  expect(hours(rows,'mac','Temperature',168,now).slice(-3).map(p=>p.value)).toEqual([-2,null,null]);
  expect(hours(rows,'mac','RAM',24,now).at(-1)?.value).toBe(75);
  for(const bad of [{...row,hour:now+3600},{...row,hour:now-1},{...row,node:'unknown'},{...row,root_used:41},{...row,samples:0},{...row,cpu_bp:10001}]){
    expect(()=>history([bad],now)).toThrow();
  }
  expect(()=>history([row,row],now)).toThrow();expect(history(null,now)).toBe(null);
});
