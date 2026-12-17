import { collectGitHubBilling } from './github/collector.mjs';
import { collectBilling } from './cloudflare/collector.mjs';

async function collectFinops({github,cloudflare,now=new Date()},{githubCollector=collectGitHubBilling,cloudflareCollector=collectBilling}={}){
  const providers={};
  for(const [name,options,collector] of [["github",github,githubCollector],["cloudflare",cloudflare,cloudflareCollector]]){
    if(!options||typeof collector!=="function"){providers[name]={status:"not_configured",data:null};continue}
    try{
      const data=await collector({...options,now});
      if(!data||data.provider!==name)throw Error("invalid provider report");
      providers[name]={status:data.status,data};
    }catch{providers[name]={status:"unavailable",data:null,error:"configuration_or_collection_failed"}}
  }
  return {schema_version:1,kind:"finops_report",collected_at:now.toISOString(),status:Object.values(providers).every(x=>x.status==="available")?"available":"partial",providers,monthly_incremental_cash_budget_usd:0,actual_total_invoice_usd:null,actual_total_cash_paid_usd:null,quota_baseline_complete:false,spending_guard_verified:false,new_potentially_billable_jobs_allowed:false,notes:"Provider windows, currencies, discounts and credit types differ; no cross-provider cost totals. Read-only collection never authorizes compute or deployment."};
}

export { collectFinops };
