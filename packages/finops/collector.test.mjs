import { test } from 'node:test';
import { collectFinops } from './collector.mjs';

async function integrationChecks(){
 const checks=[];const assert=(v,n)=>{if(!v)throw Error("FAIL "+n);checks.push(n)};
 const now=new Date("2026-12-17T00:00:00Z");
 const github={token:"fake-github"},cloudflare={token:"fake-cloudflare"};
 const g={provider:"github",status:"available",reported_metered_totals:{net_amount:3},period:{year:2026,month:12}};
 const c={provider:"cloudflare",status:"available",actual_invoice_total_usd:null,endpoints:{usage:{data:{since_utc:"2026-12-10",until_exclusive_utc:"2026-12-17"}}}};
 let seen=[];
 const options={githubCollector:async o=>{seen.push(["g",o.token,o.now]);return g},cloudflareCollector:async o=>{seen.push(["c",o.token,o.now]);return c}};
 const r=await collectFinops({github,cloudflare,now},options);
 assert(r.status==="available"&&r.providers.github.data===g&&r.providers.cloudflare.data===c,"both collectors integrated with independent windows");
 assert(seen.length===2&&seen[0][1]==="fake-github"&&seen[1][1]==="fake-cloudflare"&&seen.every(x=>x[2]===now),"provider credentials isolated and timestamp shared");
 assert(r.actual_total_invoice_usd===null&&r.actual_total_cash_paid_usd===null&&!r.new_potentially_billable_jobs_allowed&&!r.spending_guard_verified&&r.monthly_incremental_cash_budget_usd===0,"no cross-provider sums or authorization");
 const p=await collectFinops({github,cloudflare,now},{...options,githubCollector:async()=>{throw Error("fake-github")}});
 assert(p.status==="partial"&&p.providers.github.data===null&&p.providers.cloudflare.status==="available"&&!JSON.stringify(p).includes("fake-github"),"failure isolated and sanitized");
 const m=await collectFinops({github,now},options);assert(m.providers.cloudflare.status==="not_configured"&&m.status==="partial","missing provider stays unknown");
 const bad=await collectFinops({github,cloudflare,now},{...options,cloudflareCollector:async()=>g});assert(bad.providers.cloudflare.status==="unavailable","incorrect provider identity rejected");
 return checks;
}

test('FinOps offline integration assertions', async () => { console.log((await integrationChecks()).join('\n')); });
