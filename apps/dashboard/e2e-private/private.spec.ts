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
