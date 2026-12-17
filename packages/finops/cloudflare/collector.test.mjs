import { collectBilling, config } from './collector.mjs';
import { test } from 'node:test';

async function runChecks(){
  const checks=[];
  const assert=(condition,name)=>{if(!condition)throw new Error("FAIL: "+name);checks.push(name)};
  const token="test-secret-not-real",options={accountId:"a".repeat(32),token,since:"2026-12-15",until:"2026-12-17",now:new Date("2026-12-17T12:00:00Z")};
  const baseResponses=[
    {status:200,result:[{rate_plan:{id:"r2_paid",public_name:"R2 Paid",scope:"account"},currency:"USD",price:0,intent:"PAYGO",client_secrets:token}]},
    {status:200,result:[{ts:Date.parse("2026-12-15")/1000,workersRequests:0},{ts:Date.parse("2026-12-16")/1000,workersRequests:10}]},
    {status:200,result:[{amount:5,currency:"USD",hosted_invoice_url:token,description:token}]},
    {status:200,result:{confirmed_balance_cents:500,currency:"USD",eligible:true}}
  ];
  async function run(replies,opts=options){let calls=[];let n=0;const report=await collectBilling(opts,{signalFactory:()=>undefined,fetcher:async(url,init)=>{calls.push({url,init});const r=replies[n++];if(r.throw)throw new Error(token);return {status:r.status,ok:r.status>=200&&r.status<300,json:async()=>{if(r.bad)throw new Error(token);return {success:r.success??true,result:r.result,result_info:r.info}}}}});return {report,calls}}
  const good=await run(baseResponses);
  assert(good.calls.length===4&&good.calls.every(x=>x.init.method==="GET"&&x.init.redirect==="error"&&x.url.startsWith("https://api.cloudflare.com/client/v4/accounts/")&&x.init.headers.Authorization==="Bearer "+token),"fixed host, GET-only, no redirects");
  assert(good.report.status==="available"&&!good.report.quota_baseline_complete,"successful endpoints do not establish quota baseline");
  assert(good.report.endpoints.subscriptions.data.returned_price_sum_usd===0&&good.report.actual_invoice_total_usd===null,"subscription price is not invoice");
  assert(good.report.endpoints.usage.data.days[0].metrics.workersRequests===0&&good.report.endpoints.usage.data.days[0].metrics.workersKVReads===null,"observed zero distinguished from missing");
  assert(!JSON.stringify(good.report).includes(token),"raw secrets and invoice URL omitted");
  assert(good.report.endpoints.credits.data.confirmed_balance_cents===500,"credit units preserved");
  const denied=await run([baseResponses[0],{status:403},{status:429},{throw:true}]);
  assert(denied.report.status==="partial"&&denied.report.endpoints.usage.status==="denied"&&denied.report.endpoints.usage.data===null,"403 leaves usage unknown");
  assert(denied.report.endpoints.history.error==="rate_limited"&&denied.calls.length===4,"429 recorded without retry");
  assert(denied.report.endpoints.credits.error==="network_timeout_or_redirect"&&!JSON.stringify(denied.report).includes(token),"network errors sanitized");
  const missing=await run([baseResponses[0],{status:200,result:[baseResponses[1].result[0]]},baseResponses[2],baseResponses[3]]);
  assert(!missing.report.endpoints.usage.data.coverage_complete&&missing.report.endpoints.usage.data.days[1].metrics.workersRequests===null&&missing.report.status==="partial","missing days are null");
  const duplicate=await run([baseResponses[0],{status:200,result:[baseResponses[1].result[0],baseResponses[1].result[0],baseResponses[1].result[1]]},baseResponses[2],baseResponses[3]]);
  assert(!duplicate.report.endpoints.usage.data.coverage_complete,"duplicate days detected");
  const malformed=await run([{status:200,result:[]},{status:200,bad:true},{status:200,success:false,result:[]},{status:200,result:[]}]);
  assert(malformed.report.endpoints.subscriptions.data.returned_price_sum_usd===null&&malformed.report.endpoints.usage.error==="invalid_response"&&malformed.report.endpoints.history.error==="invalid_response"&&malformed.report.endpoints.credits.error==="invalid_response","empty and malformed responses do not become zero");
  let rejected=0;for(const o of [{...options,token:""},{...options,accountId:"wrong"},{...options,since:"2026-11-01"},{...options,since:"2026-02-30"}]){try{config(o)}catch{rejected++}}
  assert(rejected===4,"invalid config and date range rejected before requests");
  const paginated=await run([{...baseResponses[0],info:{total_count:2}},baseResponses[1],{...baseResponses[2],info:{total_count:20}},baseResponses[3]]);
  assert(paginated.report.status==="partial"&&paginated.report.endpoints.history.data.pagination.complete===false,"truncated pages explicit");
  const unexpected=await run([baseResponses[0],{status:200,result:{data:[{ts:1,workersRequests:7}],secret:token}},baseResponses[2],baseResponses[3]]);
  const diag=unexpected.report.endpoints.usage.diagnostic;
  assert(diag.result_type==="object"&&diag.known_container_types.data==="array"&&unexpected.report.endpoints.usage.data===null,"unexpected usage shape reported without inferring usage");
  assert(!JSON.stringify(diag).includes(token)&&!JSON.stringify(diag).includes('"secret"'),"diagnostics omit raw values and dynamic keys");
  assert(malformed.report.endpoints.usage.diagnostic.body_type==="unparseable","invalid JSON diagnosed without raw body");
  const wrap=await run([baseResponses[0],{status:200,result:{data:baseResponses[1].result,rows:2}},baseResponses[2],baseResponses[3]]);
  assert(wrap.report.status==="available"&&wrap.report.endpoints.usage.data.wrapper==="data_rows","wrapped usage supported");
  const cut=await run([baseResponses[0],{status:200,result:{data:baseResponses[1].result,rows:3}},baseResponses[2],baseResponses[3]]);
  assert(cut.report.status==="partial"&&cut.report.endpoints.usage.data.truncated,"count mismatch partial");
  const badCount=await run([baseResponses[0],{status:200,result:{data:baseResponses[1].result,rows:1}},baseResponses[2],baseResponses[3]]);
  assert(badCount.report.endpoints.usage.error==="invalid_response","impossible count rejected");
  const unknown=await run([baseResponses[0],{status:200,result:{data:[{timestamp:"2026-12-15",value:9,secret:token}],rows:1}},baseResponses[2],baseResponses[3]]);
  assert(unknown.report.status==="partial"&&unknown.report.endpoints.usage.diagnostic.known_field_types[0].ts==="undefined"&&!JSON.stringify(unknown.report).includes(token),"unknown nested shape sanitized");
  const neg=await run([baseResponses[0],{status:200,result:{data:baseResponses[1].result.map(x=>({...x,workersRequests:-1})),rows:2}},baseResponses[2],baseResponses[3]]);
  assert(neg.report.status==="partial"&&neg.report.endpoints.usage.data.days[0].metrics.workersRequests===null,"negative usage rejected");
  return checks;
}

test('offline Cloudflare billing collector checks', async () => { const checks = await runChecks(); console.log(checks.join('\n')); });
