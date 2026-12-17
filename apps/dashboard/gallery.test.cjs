const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {decodeDashboardDemo}=require(process.env.CONTRACT_MODULE);
const {renderGallery}=require(process.env.GALLERY_MODULE);
const fixture=()=>JSON.parse(fs.readFileSync(process.env.DEMO_JSON,'utf8'));
test('Rust CLI output validates and keeps zero distinct from unknown',()=>{
  const d=decodeDashboardDemo(fixture());
  assert.equal(d.github.reported_net_amount,0);
  assert.equal(d.github.remaining_compute_credit_usd,null);
  assert.equal(d.cloudflare.returned_subscription_sum_usd,0);
  assert.equal(d.policy.new_jobs_allowed,false);
});
test('rejects future versions, live claims, unsafe flags, malformed values and unknown fields',()=>{
  for(const mutate of [x=>x.schema_version=2,x=>x.source='live',x=>x.policy.new_jobs_allowed=true,x=>x.github.reported_net_amount='0',x=>x.as_of_utc='2026-02-30',x=>x.cloudflare.until_exclusive_utc='2026-12-18',x=>x.secret='example',x=>x.github.usage_endpoint='denied']){
    const x=fixture();mutate(x);assert.throws(()=>decodeDashboardDemo(x));
  }
});
test('gallery renders demo evidence, tactile tokens, themes, semantic controls',()=>{
  const html=renderGallery(fixture());
  for(const expected of ['Synthetic demo','Unknown','Not live telemetry','id="dark"','id="light"','<th scope="col">','<button disabled','prefers-reduced-motion','#EBA332','<details>']) assert.ok(html.includes(expected),expected);
  assert.doesNotMatch(html,/<script|fixture-token|https?:\/\//);
});
