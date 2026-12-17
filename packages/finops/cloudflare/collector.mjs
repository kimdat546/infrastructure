function validDate(s){return typeof s==="string"&&/^\d{4}-\d{2}-\d{2}$/.test(s)&&Number.isFinite(Date.parse(s+"T00:00:00Z"))&&new Date(s+"T00:00:00Z").toISOString().slice(0,10)===s}

function config({accountId,token,since,until,now=new Date()}){
  if(!/^[a-f0-9]{32}$/i.test(accountId??""))throw new Error("CLOUDFLARE_ACCOUNT_ID must be a 32-character hex ID");
  if(typeof token!=="string"||!token.trim()||/[\r\n]/.test(token))throw new Error("CLOUDFLARE_BILLING_TOKEN is missing or invalid");
  const today=now.toISOString().slice(0,10);
  until=until??today;
  since=since??new Date(Date.parse(until+"T00:00:00Z")-7*86400000).toISOString().slice(0,10);
  if(!validDate(since)||!validDate(until)||until>today)throw new Error("Use valid UTC dates through today");
  const days=(Date.parse(until)-Date.parse(since))/86400000;
  if(days<1||days>31)throw new Error("Usage window must be 1–31 complete UTC days");
  return {accountId,token,since,until,days};
}

function num(v){return typeof v==="number"&&Number.isFinite(v)?v:null}

function str(v,secret){return typeof v==="string"?v.replaceAll(secret,"[redacted]").replace(/[\r\n\t]/g," ").slice(0,200):null}

function bool(v){return typeof v==="boolean"?v:null}

function record(v){return v!==null&&typeof v==="object"&&!Array.isArray(v)}

function requireRows(result){if(!Array.isArray(result)||result.some(x=>!record(x)))throw new Error("invalid rows");return result}

function pageInfo(info,n){const total=Number.isInteger(info?.total_count)&&info.total_count>=0?info.total_count:null;return {returned:n,total_count:total,complete:total===null?null:total===n}}

function normalizeSubscriptions(result,info,secret){
  const items=requireRows(result).map(x=>({plan_id:str(x.rate_plan?.id,secret),plan_name:str(x.rate_plan?.public_name,secret),scope:str(x.rate_plan?.scope,secret),zone:str(x.zone?.name,secret),currency:str(x.currency,secret),reported_subscription_price:num(x.price),state:str(x.state,secret),frequency:str(x.frequency,secret),period_start:str(x.current_period_start,secret),period_end:str(x.current_period_end,secret),intent:str(x.intent,secret),included_users:num(Array.isArray(x.component_values)?x.component_values.find(c=>c?.name==="users")?.value:null)}));
  return {items,pagination:pageInfo(info,items.length),returned_price_sum_usd:items.length&&items.every(x=>x.currency==="USD"&&x.reported_subscription_price!==null)?Math.round(items.reduce((a,b)=>a+b.reported_subscription_price,0)*100)/100:null,price_sum_scope:"returned subscriptions only; not invoice, accrued cost or cash paid"};
}

function normalizeUsage(result,info,secret,c){
  const metrics=["workersRequests","workersKVReads","streamMinutesViewed","rateLimitingRequestsAllowed","loadBalancingQueries","argoAcceleratedBytes","imageResizingRequests","spectrumBytesTransferred","mediaUniqueTransformations"];
  const start=Date.parse(c.since)/1000,end=Date.parse(c.until)/1000;
  const wrapped=record(result)&&Array.isArray(result.data);
  const raw=wrapped?result.data:result;
  const declared=wrapped?result.rows:null;
  if(wrapped&&(!Number.isSafeInteger(declared)||declared<raw.length))throw new Error("invalid wrapper count");
  const truncated=wrapped&&declared!==raw.length;
  const rows=requireRows(raw).map(x=>({ts:num(x.ts),metrics:Object.fromEntries(metrics.map(k=>[k,Number.isFinite(x[k])&&x[k]>=0?x[k]:null]))}));
  const byDay=new Map();
  let invalid=0;
  for(const row of rows){if(!Number.isInteger(row.ts)||row.ts<start||row.ts>=end||row.ts%86400!==0||byDay.has(row.ts)){invalid++;continue}byDay.set(row.ts,row)}
  const days=Array.from({length:c.days},(_,i)=>byDay.get(start+i*86400)??{ts:start+i*86400,metrics:Object.fromEntries(metrics.map(k=>[k,null]))});
  return {since_utc:c.since,until_exclusive_utc:c.until,granularity:"day",expected_days:c.days,observed_days:byDay.size,unexpected_or_duplicate_rows:invalid,coverage_complete:byDay.size===c.days&&invalid===0&&!truncated,wrapper:wrapped?'data_rows':'array',declared_rows:declared,truncated,days,notes:"Only provider-returned billing metrics. Missing metrics remain null. Not a quota total or invoice. R2 and D1 usage require separate analytics."};
}

function normalizeHistory(result,info,secret){
  const items=requireRows(result).map(x=>({occurred_at:str(x.occurred_at,secret),type:str(x.type,secret),action:str(x.action,secret),status:str(x.status,secret),currency:str(x.currency,secret),amount:num(x.amount),amount_to_pay:num(x.amount_to_pay)}));
  return {items,pagination:pageInfo(info,items.length),scope:"first page only; no invoice totals inferred"};
}

function normalizeCredits(result,info,secret){
  if(!record(result))throw new Error("invalid credit record");
  return {currency:str(result.currency,secret),confirmed_balance_cents:num(result.confirmed_balance_cents),original_amount_cents:num(result.original_amount_cents),percent_consumed:num(result.percent_consumed),days_remaining:num(result.days_remaining),eligible:bool(result.eligible),has_record:bool(result.has_record),valid_from:str(result.valid_from,secret),valid_to:str(result.valid_to,secret)};
}

function usageShape(body){
  const type=v=>v===null?"null":Array.isArray(v)?"array":typeof v;
  const r=record(body)?body.result:undefined;
  const sample=(Array.isArray(r)?r:record(r)&&Array.isArray(r.data)?r.data:[]).slice(0,3);
  const fields=["ts","workersRequests","workersKVReads"];
  return {body_type:type(body),success_type:type(record(body)?body.success:undefined),
    success_is_true:record(body)&&body.success===true,result_type:type(r),
    result_count:Array.isArray(r)?r.length:null,nested_data_count:record(r)&&Array.isArray(r.data)?r.data.length:null,
    known_container_types:Object.fromEntries(["data","rows","usage","result"].map(k=>[k,type(record(r)?r[k]:undefined)])),
    sample_row_types:sample.map(type),
    known_field_types:sample.map(row=>Object.fromEntries(fields.map(k=>[k,type(record(row)?row[k]:undefined)])))};
}

async function collectBilling(options,{fetcher=globalThis.fetch,signalFactory=()=>AbortSignal.timeout(10000)}={}){
  const c=config(options), root="https://api.cloudflare.com/client/v4/accounts/"+c.accountId;
  const q="metrics=workersRequests%2CworkersKVReads&time_delta=day&limit=100&since="+encodeURIComponent(c.since+"T00:00:00Z")+"&until="+encodeURIComponent(new Date(Date.parse(c.until+"T00:00:00Z")-1000).toISOString());
  const tasks=[["subscriptions","/subscriptions",normalizeSubscriptions],["usage","/billing/usage?"+q,normalizeUsage],["history","/billing/history?page=1&per_page=20",normalizeHistory],["credits","/billing/credits",normalizeCredits]];
  const endpoints={};
  for(const [name,path,normalize] of tasks){
    let response;
    try{response=await fetcher(root+path,{method:"GET",redirect:"error",headers:{Authorization:"Bearer "+c.token,Accept:"application/json"},signal:signalFactory()})}
    catch{endpoints[name]={status:"unavailable",http_status:null,error:"network_timeout_or_redirect",data:null};continue}
    const status=response.status;
    if(!response.ok){endpoints[name]={status:status===401||status===403?"denied":"unavailable",http_status:status,error:status===429?"rate_limited":"http_error",data:null};continue}
    let diagnostic=null;
    try{
      const body=await response.json();
      if(name==="usage")diagnostic=usageShape(body);
      if(!record(body)||body.success!==true||body.result===null||body.result===undefined)throw new Error("invalid envelope");
      endpoints[name]={status:"ok",http_status:status,error:null,data:normalize(body.result,body.result_info,c.token,c)};
      if(name==="usage"&&(!endpoints[name].data.coverage_complete||endpoints[name].data.days.some(d=>d.metrics.workersRequests===null)))endpoints[name].diagnostic=diagnostic;
    }catch{endpoints[name]={status:"unavailable",http_status:status,error:"invalid_response",data:null,...(name==="usage"?{diagnostic:diagnostic??{body_type:"unparseable"}}:{})}}
  }
  const complete=Object.values(endpoints).every(x=>x.status==="ok")&&endpoints.usage.data.coverage_complete&&endpoints.usage.data.days.every(x=>x.metrics.workersRequests!==null)&&endpoints.subscriptions.data.items.length>0&&endpoints.subscriptions.data.pagination.complete!==false;
  return {schema_version:1,provider:"cloudflare",collected_at:(options.now??new Date()).toISOString(),source:"Cloudflare REST API via scoped token",status:complete?"available":"partial",cash_paid_usd:null,actual_invoice_total_usd:null,accrued_cost_usd:null,quota_baseline_complete:false,endpoints,notes:"Endpoint success is not proof of zero cost. This collector does not establish the full quota baseline or authorize paid work."};
}

export { collectBilling, config };
