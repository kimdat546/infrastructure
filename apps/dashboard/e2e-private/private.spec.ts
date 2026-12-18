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
