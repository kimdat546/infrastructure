function githubConfig({username,token,year,month,now=new Date()}){
  if(typeof username!=="string"||!/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?$/.test(username)||username.includes("--"))throw Error("invalid GitHub username");
  if(typeof token!=="string"||!token.trim()||/\s/.test(token))throw Error("invalid GitHub billing token");
  if(year!==undefined&&!/^\d{4}$/.test(String(year)))throw Error("invalid year");
  if(month!==undefined&&!/^(?:0?[1-9]|1[0-2])$/.test(String(month)))throw Error("invalid month");
  year=year===undefined?now.getUTCFullYear():Number(year);month=month===undefined?now.getUTCMonth()+1:Number(month);
  if(year<2008||year>now.getUTCFullYear()||(year===now.getUTCFullYear()&&month>now.getUTCMonth()+1))throw Error("invalid billing month");
  return {username,token,year,month};
}

function object(v){return v!==null&&typeof v==="object"&&!Array.isArray(v)}

function safeString(v,secret){return typeof v==="string"&&v.trim()?v.replaceAll(secret,"[redacted]").replace(/[\x00-\x1f\x7f]/g," ").slice(0,200):null}

function number(v){return typeof v==="number"&&Number.isFinite(v)?v:null}

function sumKnown(rows,key){
  if(!rows.length||rows.some(x=>number(x[key])===null))return null;
  const n=rows.reduce((s,x)=>s+x[key],0);
  return Number.isFinite(n)?Math.round(n*1e8)/1e8:null;
}

function normalizeUsage(body,c,summary=false,hasNext=false){
  if(!object(body)||!Array.isArray(body.usageItems)||body.usageItems.some(x=>!object(x)))throw Error("invalid billing response");
  if(summary&&body.user!==undefined&&(typeof body.user!=="string"||body.user.toLowerCase()!==c.username.toLowerCase()))throw Error("unexpected summary account");
  if(summary&&body.timePeriod&&(body.timePeriod.year!==c.year||(body.timePeriod.month!==undefined&&body.timePeriod.month!==c.month)))throw Error("unexpected summary period");
  const prefix=String(c.year)+"-"+String(c.month).padStart(2,"0")+"-";
  const clean=x=>safeString(x,c.token);
  const rows=body.usageItems.map(x=>{
    const date=summary?null:clean(x.date);
    if(!summary&&(!date||!date.startsWith(prefix)||!/^\d{4}-\d{2}-\d{2}$/.test(date)||!Number.isFinite(Date.parse(date))||new Date(Date.parse(date)).toISOString().slice(0,10)!==date))throw Error("row outside requested month");
    return {date,product:clean(x.product),sku:clean(x.sku),unit_type:clean(x.unitType),repository:summary?null:clean(x.repositoryName),quantity:number(summary?x.grossQuantity:x.quantity),discount_quantity:summary?number(x.discountQuantity):null,net_quantity:summary?number(x.netQuantity):null,gross_amount:number(x.grossAmount),discount_amount:number(x.discountAmount),net_amount:number(x.netAmount)};
  });
  const groups=new Map();
  for(const row of rows){
    const key=JSON.stringify([row.product,row.sku,row.unit_type]);
    if(!groups.has(key))groups.set(key,[]);
    groups.get(key).push(row);
  }
  const aggregates=[...groups.values()].map(items=>({product:items[0].product,sku:items[0].sku,unit_type:items[0].unit_type,rows:items.length,quantity:sumKnown(items,"quantity"),gross_amount:sumKnown(items,"gross_amount"),discount_amount:sumKnown(items,"discount_amount"),net_amount:sumKnown(items,"net_amount")}));
  const totals={gross_amount:sumKnown(rows,"gross_amount"),discount_amount:sumKnown(rows,"discount_amount"),net_amount:sumKnown(rows,"net_amount")};
  const reconciles=rows.length>0&&rows.every(x=>x.gross_amount!==null&&x.discount_amount!==null&&x.net_amount!==null&&Math.abs(x.gross_amount-x.discount_amount-x.net_amount)<=0.00001);
  const complete=!hasNext&&rows.length>0&&rows.every(x=>x.product!==null&&x.sku!==null&&x.unit_type!==null&&x.quantity!==null)&&reconciles&&Object.values(totals).every(x=>x!==null);
  return {row_count:rows.length,has_next_page:hasNext,coverage_status:complete?"reported_rows_valid":"partial_or_empty",amounts_reconcile:reconciles,rows,by_product_sku_unit:aggregates,returned_rows_totals:totals,amount_currency:null,amount_currency_note:"Usage endpoint does not return a currency field; amounts retained in provider-reported units. Confirm billing currency separately.",notes:"Totals cover returned rows only. Not a final invoice, spending budget, quota balance or cash paid. Discounts may include public runner and other discounts; do not subtract all discounts from included compute credit."};
}

async function denialDiagnostic(response){
  const h=k=>response.headers?.get?.(k)??null;
  let message="";
  try{const b=await response.json();if(typeof b?.message==="string")message=b.message.slice(0,500).toLowerCase()}catch{}
  return {category:h("x-ratelimit-remaining")==="0"||/rate limit/.test(message)?"rate_limit":/resource not accessible/.test(message)?"resource_not_accessible":/enhanced billing/.test(message)?"enhanced_billing_mentioned":/user-agent/.test(message)?"user_agent_mentioned":"unknown",
    accepted_plan_read:/(?:^|[;,\s])plan=read(?:$|[;,\s])/.test(h("x-accepted-github-permissions")??""),retry_after_present:h("retry-after")!==null};
}
async function collectGitHubBilling(options,{fetcher=globalThis.fetch,signalFactory=()=>AbortSignal.timeout(10000)}={}){
  const c=githubConfig(options);
  const root="https://api.github.com/users/"+encodeURIComponent(c.username)+"/settings/billing/usage";
  const query="?year="+c.year+"&month="+c.month;
  const endpoints={};
  for(const [name,url] of [["usage",root+query],["summary",root+"/summary"+query]]){
    let response;
    try{response=await fetcher(url,{method:"GET",redirect:"error",headers:{Authorization:"Bearer "+c.token,Accept:"application/vnd.github+json","X-GitHub-Api-Version":"2026-03-10","User-Agent":"personal-infrastructure-finops/1"},signal:signalFactory()})}
    catch{endpoints[name]={status:"unavailable",http_status:null,error:"network_timeout_or_redirect",data:null};continue}
    if(!response.ok){const status=response.status;endpoints[name]={status:status===401||status===403?"denied":"unavailable",http_status:status,error:status===429?"rate_limited":"http_error",data:null,...(status===403||status===429?{diagnostic:await denialDiagnostic(response)}:{})};continue}
    try{
      const link=response.headers?.get?.("link")??"";
      const body=await response.json();
      endpoints[name]={status:"ok",http_status:response.status,error:null,data:normalizeUsage(body,c,name==="summary",/rel\s*=\s*["']?next\b/i.test(link))};
    }catch{endpoints[name]={status:"unavailable",http_status:response.status,error:"invalid_response",data:null}}
  }
  const primary=endpoints.usage.data;
  return {schema_version:1,provider:"github",collected_at:(options.now??new Date()).toISOString(),source:"GitHub personal billing REST API",period:{year:c.year,month:c.month,timezone:"UTC",kind:"calendar_month"},status:primary?.coverage_status==="reported_rows_valid"?"available":"partial",primary_endpoint:"usage",summary_preview:true,reported_metered_totals:primary?.coverage_status==="reported_rows_valid"?primary.returned_rows_totals:null,actual_invoice_total_usd:null,cash_paid_usd:null,accrued_cost_usd:null,quota_baseline_complete:false,remaining_compute_credit_usd:null,spending_budget_usd:null,stop_usage_when_limit_reached:null,endpoints,notes:"Do not sum usage and summary. Summary is preview and supplementary. No personal budget verification, quota balance or invoice inference."};
}

export { collectGitHubBilling, githubConfig };
