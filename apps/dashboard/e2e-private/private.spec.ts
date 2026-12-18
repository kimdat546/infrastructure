import {test,expect} from '@playwright/test';
const snapshot={schema_version:1,source:'unconnected',observed_at_utc:null,sections:['overview','compute','machines','projects','network','finops','activity','policies'].map(id=>({id,status:'not_connected',records:null})),policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false}};
test('private build uses API on all routes without synthetic fallback',async({page})=>{
  await page.route('**/api/v1/dashboard',r=>r.fulfill({json:snapshot}));
  await page.goto('/');
  for(const name of ['Overview','Compute','Machines','Projects','Network','FinOps','Activity','Policies']){
    await page.getByRole('navigation').getByRole('link',{name,exact:true}).click();
    await expect(page.getByRole('heading',{name,exact:true})).toBeVisible();
    await expect(page.getByText('Authenticated read-only API')).toBeVisible();
    await expect(page.getByRole('row',{name:/Actual invoice Unknown/})).toBeVisible();
    await expect(page.getByText('No provider records loaded')).toBeVisible();
    await expect(page.getByText('Synthetic preview only')).toHaveCount(0);
  }
});
test('denial and malformed evidence never show demo or successful connection',async({page})=>{
  await page.route('**/api/v1/dashboard',r=>r.fulfill({status:401,json:{error:'unauthorized'}}));
  await page.goto('/');
  await expect(page.getByRole('alert')).toContainText('Access denied');
  await expect(page.getByText('Authenticated read-only API')).toHaveCount(0);
  await page.unroute('**/api/v1/dashboard');
  await page.route('**/api/v1/dashboard',r=>r.fulfill({json:{...snapshot,policy:{...snapshot.policy,new_jobs_allowed:true}}}));
  await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(page.getByRole('alert')).toContainText('API unavailable');
  await expect(page.getByText('No provider records loaded')).toHaveCount(0);
  await expect(page.getByText('Synthetic preview only')).toHaveCount(0);
});

test('provider counters fail closed on contradictions and clear old results',async({page})=>{
  const report={
    schema_version:3,source:'provider_inventory',observed_unix:1800000000,stale:false,
    counts:{workers:8,pages:0,d1:1,r2:2,zones:4,access:3,tunnels:null},
    policy:snapshot.policy,
    github:{public:4,private:2,total:6,archived:1},
    vercel:{projects:4,ready:2,failed:1,missing:1,other:0},
    billing:{subscriptions:0,usage:'denied',credits:'unknown',costs:'not_found'}
  };
  let body:unknown=report;
  await page.route('**/api/v1/dashboard',r=>r.fulfill({json:body}));
  await page.goto('/');
  await expect(page.getByRole('region',{name:'Provider summary'})).toBeVisible();
  await expect(page.getByRole('row',{name:/Tunnels Unknown/})).toBeVisible();
  await expect(page.getByRole('row',{name:/Pages projects 0/})).toBeVisible();
  for (const change of [
    {github:{...report.github,total:7}},
    {vercel:{...report.vercel,ready:4}},
    {billing:{...report.billing,usage:'paid'}},
    {policy:{...report.policy,new_jobs_allowed:true}},
    {counts:{...report.counts,workers:-1}},
    {extra:'unexpected'}
  ]) {
    body={...report,...change};
    const done=page.waitForResponse('**/api/v1/dashboard');
    await page.getByRole('button',{name:'Refresh evidence'}).click();
    await done;
    await expect(page.getByRole('alert')).toContainText('API unavailable');
    await expect(page.getByRole('region',{name:'Provider summary'})).toHaveCount(0);
  }
});

test('machine file preview stays local, rejects unexpected data and clears on refresh',async({page})=>{
  const network:string[]=[];
  const now=Math.floor(Date.now()/1000);
  await page.route('**/api/v1/dashboard',r=>r.fulfill({json:{
    schema_version:2,source:'cloudflare_inventory',observed_unix:now,stale:false,policy:snapshot.policy,
    counts:{workers:1,pages:0,d1:1,r2:1,zones:1,access:1,tunnels:0}
  }}));
  await page.route('**/api/v1/machines',r=>r.fulfill({contentType:'application/json',body:'null'}));
  await page.goto('/machines/');
  await expect(page.getByText('Remote feed disconnected')).toBeVisible();
  const file=page.getByLabel('Local JSON');
  const input={schema:1,node:'lab',observed:now-1800,cpu_bp:5040,memory_bytes:[1024,0],network_bps:null,
    uptime_s:0,root_bytes:null};
  const choose=(o:object)=>file.setInputFiles({name:'preview.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(o))});
  page.on('request',r=>network.push(r.url()));
  await choose(input);
  await expect(page.getByText('Local file · Unverified · Stale')).toBeVisible();
  await expect(page.getByText('50.4%')).toBeVisible();
  for(const change of [{node:'unknown'},{ip:'not-allowed'},{memory_bytes:[1,2]},{observed:now+1800},{cpu_bp:10001}]){
    await choose({...input,...change});
    await expect(page.getByRole('alert')).toContainText('Invalid or oversized sample');
    await expect(page.getByText('50.4%')).toBeVisible();
  }
  expect(network).toEqual([]);
  await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(page.getByText('Remote feed disconnected')).toBeVisible();
  await expect(page.getByText('50.4%')).toHaveCount(0);
});
