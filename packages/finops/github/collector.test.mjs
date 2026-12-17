import { test } from 'node:test';
import { collectGitHubBilling, githubConfig } from './collector.mjs';

async function githubChecks(){
 const checks=[];const assert=(v,n)=>{if(!v)throw Error("FAIL "+n);checks.push(n)};
 const token="offline-test-secret",opts={username:"kimdat546",token,year:2026,month:12,now:new Date("2026-12-17T12:00:00Z")};
 const row={date:"2026-12-15",product:"Actions",sku:"Actions Linux",unitType:"minutes",quantity:100,grossAmount:.6,discountAmount:.6,netAmount:0,repositoryName:"kimdat546/example",secret:token};
 const row2={...row,date:"2026-12-16",quantity:50,grossAmount:.3,discountAmount:0,netAmount:.3};
 const storage={...row,sku:"Actions Storage",unitType:"GB-hours",quantity:2,grossAmount:.2,discountAmount:.1,netAmount:.1};
 const summary={user:"kimdat546",timePeriod:{year:2026,month:12},usageItems:[{product:"Actions",sku:"actions_linux",unitType:"minutes",grossQuantity:150,discountQuantity:100,netQuantity:50,grossAmount:.9,discountAmount:.6,netAmount:.3}]};
 async function run(replies,options=opts){const calls=[];let i=0;const result=await collectGitHubBilling(options,{signalFactory:()=>undefined,fetcher:async(url,init)=>{calls.push({url,init});const r=replies[i++];if(r.throw)throw Error(token);return {ok:r.status===200,status:r.status,headers:{get:()=>r.link??null},json:async()=>{if(r.invalid)throw Error(token);return r.body}}}});return {result,calls}}
 const valid=[{status:200,body:{usageItems:[row,row2,storage]}},{status:200,body:summary}];
 const good=await run(valid),g=good.result;
 assert(good.calls.length===2&&good.calls.every(x=>x.url.startsWith("https://api.github.com/users/kimdat546/settings/billing/usage")&&x.url.endsWith("?year=2026&month=12")&&x.init.method==="GET"&&x.init.redirect==="error"&&x.init.headers.Authorization==="Bearer "+token&&x.init.headers["X-GitHub-Api-Version"]==="2026-03-10"),"fixed GitHub GET endpoints, version, period, no redirects");
 assert(g.status==="available"&&g.reported_metered_totals.net_amount===.4,"usage amount arithmetic");
 assert(g.endpoints.usage.data.by_product_sku_unit.length===2&&g.endpoints.usage.data.by_product_sku_unit[0].quantity===150,"aggregate by product SKU and unit only");
 assert(g.endpoints.summary.data.rows[0].quantity===150&&g.reported_metered_totals.gross_amount===1.1,"summary grossQuantity normalized without double counting");
 assert(g.actual_invoice_total_usd===null&&g.remaining_compute_credit_usd===null&&g.spending_budget_usd===null&&!g.quota_baseline_complete,"no invoice, credit or budget inference");
 assert(!JSON.stringify(g).includes(token)&&g.endpoints.usage.data.rows[0].net_amount===0,"observed zero retained; secrets omitted");
 const denied=await run([{status:403},valid[1]]);assert(denied.result.status==="partial"&&denied.result.reported_metered_totals===null&&denied.result.endpoints.usage.status==="denied","403 not replaced by summary");
 const optional=await run([valid[0],{status:404}]);assert(optional.result.status==="available"&&optional.result.endpoints.summary.status==="unavailable","preview failure does not discard primary");
 const limited=await run([{status:429},{throw:true}]);assert(limited.calls.length===2&&limited.result.endpoints.usage.error==="rate_limited"&&!JSON.stringify(limited.result).includes(token),"no retry and sanitized network error");
 const empty=await run([{status:200,body:{usageItems:[]}},{status:200,body:{usageItems:[]}}]);assert(empty.result.reported_metered_totals===null&&empty.result.status==="partial","empty data stays unknown");
 const missing=await run([{status:200,body:{usageItems:[{...row,netAmount:undefined}]}},valid[1]]);assert(missing.result.reported_metered_totals===null&&missing.result.endpoints.usage.data.rows[0].net_amount===null,"missing amount not zero");
 const mismatch=await run([{status:200,body:{usageItems:[{...row,netAmount:1}]}},valid[1]]);assert(mismatch.result.status==="partial"&&!mismatch.result.endpoints.usage.data.amounts_reconcile,"amount mismatch blocks primary totals");
 const page=await run([{...valid[0],link:'<https://api.github.com/example>; rel="next"'},valid[1]]);assert(page.result.status==="partial"&&page.calls.length===2,"pagination detected, no blind following");
 const wrong=await run([{status:200,body:{usageItems:[{...row,date:"2026-11-01"}]}},{status:200,body:{...summary,user:"other"}}]);assert(wrong.result.endpoints.usage.error==="invalid_response"&&wrong.result.endpoints.summary.error==="invalid_response","period and account mismatch rejected");
 const malformed=await run([{status:200,invalid:true},{status:200,body:{usageItems:"not rows"}}]);assert(malformed.result.endpoints.usage.error==="invalid_response"&&malformed.result.endpoints.summary.error==="invalid_response","malformed JSON and schema handled");
 let count=0;for(const invalid of [{...opts,username:"../x"},{...opts,token:""},{...opts,month:13},{...opts,year:2027}]){try{githubConfig(invalid)}catch{count++}}
 assert(count===4,"invalid config rejected");
 const limited403=await run([{status:403,body:{message:"API rate limit exceeded "+token}},valid[1]]);
 assert(limited403.result.endpoints.usage.diagnostic.category==="rate_limit"&&!JSON.stringify(limited403.result).includes(token),"403 classified without raw error");
 const perm=await run([{status:403,body:{message:"Resource not accessible by personal access token"}},valid[1]]);
 assert(perm.result.endpoints.usage.diagnostic.category==="resource_not_accessible","permission category not root cause proof");
 return checks;
}

test('GitHub offline billing assertions', async () => { console.log((await githubChecks()).join('\n')); });
