// Entirely synthetic demonstration. No production telemetry or account records.
import type {OverviewData} from './overview-data.ts';
import type {SampleV2} from './machine.ts';
import type {Hour} from './machine-history.ts';

export function demoOverviewData(now=Date.now(),warn=false):OverviewData{
  const t=Math.floor(now/1000),start=t-t%86400,end=t-t%60;
  const samples:SampleV2[]=(['mac','thinkpad-e480','vps'] as const).map((node,i)=>({
    schema:2,node,observed:t-180-i*35,cpu_bp:[2300,1500,2100][i],
    memory_bytes:[16,8,4].map(n=>n*2**30).slice(i,i+1).concat([Math.floor([7,4,2.5][i]*2**30)]) as [number,number],
    root_bytes:[500_000_000_000,warn&&i===0?41_000_000_000:[262_000_000_000,372_000_000_000,310_000_000_000][i]],
    network_bps:[125_000,20_000],uptime_s:172800+i*3600,load_x100:[130,95,80],
    swap_bytes:[0,2**30],psi_bp:i===0?null:{cpu:[5,4,3],memory:[0,0,0,0,0,0],io:[0,0,0,0,0,0]},
    temp_dc:i===1?510:null,mem_pressure:i===0?'normal':null,thermal:i===0?'nominal':null,cpu_limit_pct:i===0?100:null
  }));
  const history:Hour[]=samples.flatMap((s,i)=>Array.from({length:168},(_,j)=>{
    const total=s.memory_bytes![0],disk=s.root_bytes!;
    return {node:s.node as Hour['node'],hour:t-t%3600-(167-j)*3600,samples:12,cpu_bp:Math.round(1800+900*Math.sin(j/9+i)+350*Math.cos(j*1.7)),
      memory_used:Math.round(total*(.5+.07*Math.sin(j/12+i))),memory_total:total,root_used:disk[0]-disk[1],root_total:disk[0],rx_bps:125000,tx_bps:20000,load1_x100:130,swap_used:0,swap_total:2**30,psi_cpu_bp:4,psi_memory_bp:0,psi_memory_full_bp:0,psi_io_bp:0,temp_dc_max:i===1?Math.round(510+75*Math.sin(j/12)):null,mem_pressure_max:i===0?0:null,thermal_max:i===0?0:null,cpu_limit_min:i===0?100:null};
  }));
  const req=warn?86420:12520,errors=warn?22:0,period=new Date(now).toISOString().slice(0,7);
  return {status:'ready',pending:false,billingRecheckPending:false,lastRead:now-120000,machines:samples,history,events:[],
    services:{observed_unix:t-180,actions:{private_minutes:warn?1870:120,compute_used_usd:warn?9.5:0.6,compute_included_usd:10},ci:{state:warn?'failure':'success',finished_unix:t-7200},backup:{last_success_unix:t-86400},expiries:[{id:'hosting',date:new Date(now+150*86400000).toISOString().slice(0,10)},{id:'vps',date:new Date(now+300*86400000).toISOString().slice(0,10)}]},
    billing:{state:'ready',expiresAt:now+900000,stale:false,summary:{schema_version:1,source:'github_usage_summary',scope:'personal_account',amounts_reconcile:true,account:'fixture-user',period,collected_at:new Date(now).toISOString(),currency:null,gross_amount:0,discount_amount:0,net_amount:0,groups:[{product:'Actions',sku:'fixture',unit_type:'minutes',quantity:120,gross_amount:0,discount_amount:0,net_amount:0}]}},
    snapshot:{schema_version:6,source:'provider_inventory',observed_unix:t,stale:false,
      counts:{workers:3,pages:1,d1:1,r2:1,zones:1,access:1,tunnels:null},policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false},github:{public:3,private:2,archived:0,total:5},vercel:{projects:null,ready:null,failed:null,missing:null,other:null},billing:{subscriptions:1,usage:'unknown',credits:'unknown',costs:'unknown'},
      traffic:{start,end,account:{requests:req,errors,subrequests:100},dashboard:{requests:100,errors:0,subrequests:20}},
      days:Array.from({length:30},(_,i)=>[start-(30-i)*86400,1000,0,20]),
      reference:{basis:'owner_reported_workers_free',daily_requests:100000,reset_unix:start+86400,window_closed:false,threshold_pct:warn?70:null,verified_remaining:null}
    }};
}
