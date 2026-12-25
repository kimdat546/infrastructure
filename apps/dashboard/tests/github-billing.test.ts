// Standalone Node 24 suite. Test records are invented; none are shipped to clients.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {billingView,displayNumber,privateView} from '../src/lib/github-billing.ts';

const now=Date.parse('2024-04-17T10:20:29.999Z');
const summary={
  schema_version:1, source:'github_usage_summary', scope:'personal_account',amounts_reconcile:true,account:'fixture-user',
  period:'2024-04',collected_at:'2024-04-16T10:20:30.000Z',currency:null,
  gross_amount:.320000000375,discount_amount:.320000000125,net_amount:.00000000025,
  groups:[
    {product:'Actions',sku:'example-runner',unit_type:'minutes',quantity:8,gross_amount:.32,discount_amount:.32,net_amount:0},
    {product:'Actions',sku:'example-storage',unit_type:'gigabyte-hours',quantity:1.125,
      gross_amount:.000000000375,discount_amount:.000000000125,net_amount:.00000000025}
  ]
};
const context=(report:unknown=summary,at=now)=>({expected_account:'fixture-user',expected_period:'2024-04',
  expires_at_unix:Math.floor(at/1000)+900,verified_monthly_summary:report});
const state=(s:unknown)=>billingView(context(s),now).state;
const inv={source:'unit-test-inventory'};
const check=(v:unknown)=>{assert.deepEqual(v,inv);return inv;};
const response=(data:unknown)=>Response.json(data,{headers:{'cache-control':'private, no-store'}});
async function load(r:Response,finops=true) {
  let count=0;const signal=new AbortController().signal;
  const result=await privateView(finops,signal,check,async(url,i)=>{
    count++;assert.equal(url,'/api/v1/dashboard');assert.equal(i?.credentials,'same-origin');
    assert.equal(i?.cache,'no-store');assert.equal(i?.redirect,'error');assert.equal(i?.signal,signal);
    assert.equal(new Headers(i?.headers).get('X-Infra-View'),finops?'finops-v1':null);
    return r;
  },()=>now);
  assert.equal(count,1);
  return result;
}
test('one verified month, typed per-SKU units, discount, positive sub-cent net and a real zero',()=>{
  const v=billingView(context(),now);assert.equal(v.state,'ready');
  if(v.state!=='ready')return;
  assert.equal(v.stale,false);assert.equal(v.summary.groups[0].net_amount,0);
  assert.equal(v.summary.currency,null);assert.equal(displayNumber(v.summary.net_amount),'0.00000000025');
  assert.equal(displayNumber(v.summary.gross_amount),'0.320000000375');assert.equal(displayNumber(1e-18),'0.000000000000000001');
  assert.equal(displayNumber(0),'0');
});
test('exact stale boundary uses collection time, not billing month; stale does not become unknown',()=>{
  const v=billingView(context(summary,now+1),now+1);
  assert.equal(v.state,'ready');if(v.state==='ready')assert.equal(v.stale,true);
  assert.equal(state({...summary,collected_at:'2024-04-40T10:20:30.000Z'}),'unavailable');
  assert.equal(state({...summary,collected_at:'2024-04-18T10:20:30.000Z'}),'unavailable');
  assert.equal(state({...summary,collected_at:'2024-03-30T10:20:30.000Z'}),'unavailable');
});
test('account, scope, source, period, extra/private fields and malformed rows fail closed',()=>{
  for(const delta of [{amounts_reconcile:0},{amounts_reconcile:'true'},{amounts_reconcile:undefined},{account:'other-user'},{period:'2024-03'},{source:'github_usage_detail'},
    {scope:'repository'},{currency:'USD'},{schema_version:2},{repositoryName:'example'},{groups:[]},
    {groups:Array(257).fill(summary.groups[0])},{groups:[...summary.groups,summary.groups[0]]},
    {groups:[{...summary.groups[0],repositoryName:'example'},summary.groups[1]]},
    {groups:[{...summary.groups[0],gross_amount:-1},summary.groups[1]]},
    {groups:[{...summary.groups[0],quantity:Infinity},summary.groups[1]]},
    {groups:[{...summary.groups[0],unit_type:'\n'},summary.groups[1]]},
    {net_amount:0},{net_amount:5}, {net_amount:null}, {gross_amount:'0'}]){
    assert.equal(state({...summary,...delta}),'unavailable');
  }
  assert.equal(state(null),'unavailable');
  assert.equal(billingView({...context(),expected_account:'unrelated-test'},now).state,'unavailable');
  assert.equal(billingView({...context(),expected_period:'2024-05'},now).state,'unavailable');
});
test('owner lease expires exactly on boundary; never accepts client extension beyond max session',()=>{
  for(const exp of [NaN,0,'tomorrow',now/1000-1,Math.ceil(now/1000)+900]){
    assert.deepEqual(billingView({...context(),expires_at_unix:exp},now),{state:'unavailable'});
  }
  const exp=context().expires_at_unix;
  assert.deepEqual(billingView(context(),exp*1000),{state:'unavailable'});
});
test('legacy v6 returns unknown; no second endpoint, dummy defaults, or detail fallback',async()=>{
  for(const flag of [true,false]){
    assert.deepEqual(await load(response(inv),flag),{snapshot:inv,billing:{state:'not_connected'}});
  }
  assert.equal((await load(response({inventory:inv,github_billing_view:context()}))).billing.state,'ready');
  assert.equal((await load(response({inventory:inv,github_billing_view:context(null)}))).billing.state,'unavailable');
  await assert.rejects(()=>load(response({inventory:inv,github_billing_view:context()}),false));
});
test('401, 403, login HTML, missing no-store, broken JSON and oversized streams never expose evidence',async()=>{
  for(const status of [401,403]) await assert.rejects(()=>load(new Response(null,{status})),/Access denied/);
  for(const r of [new Response('<html>',{headers:{'content-type':'text/html'}}),
    Response.json({inventory:inv,github_billing_view:context()}),new Response('oops',{headers:{'content-type':'application/json'}}),
    new Response('{}',{headers:{'content-length':'2147483647','content-type':'application/json'}}),
    new Response(' '.repeat(1_048_577),{headers:{'content-type':'application/json'}})])
    await assert.rejects(()=>load(r));
});

test('wire precision: underflow or lossy JSON token may not masquerade as reported zero or exact quantity',async()=>{
  for(const raw of ['1e-999','1.0000000000000000001','1e-19']){
    const json=JSON.stringify({inventory:inv,github_billing_view:context()})
      .replace('"quantity":8','"quantity":'+raw);
    const r=new Response(json,{headers:{'cache-control':'no-store','content-type':'application/json'}});
    assert.equal((await load(r)).billing.state,'unavailable');
  }
});
test('aggregated row rounding does not re-price or reject the independent reported net',async()=>{
  // Two raw rows may each differ by .000009 under the collector's 1e-5 row
  // tolerance. Aggregating their reported net must not introduce a group gate.
  const amounts={gross_amount:2,discount_amount:2,net_amount:.000018};
  const aggregated={...summary,...amounts,groups:[{...summary.groups[0],quantity:2,...amounts}]};
  const r=await load(response({inventory:inv,github_billing_view:context(aggregated)}));
  assert.equal(r.billing.state,'ready');
  if(r.billing.state==='ready')assert.equal(displayNumber(r.billing.summary.net_amount),'0.000018');
});
