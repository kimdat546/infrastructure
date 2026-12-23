// Route-level fixtures only. Optional screenshots of the actual private Svelte pages, never a signed-in account.
import {test,expect} from '@playwright/test';

test('FinOps and Activity distinguish measured usage and audit scope on all layouts',async({page})=>{
  const now=Date.parse('2026-04-18T12:00:00Z')/1000,day=86400,midnight=now-now%day;
  await page.clock.setFixedTime(new Date(now*1000));
  const policy={incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false};
  const inventory={schema_version:4,source:'provider_inventory',observed_unix:now,stale:false,policy,
    counts:{workers:2,pages:1,d1:3,r2:1,zones:4,access:2,tunnels:0},
    github:{public:2,private:1,total:3,archived:0},vercel:{projects:null,ready:null,failed:null,missing:null,other:null},
    billing:{subscriptions:5,usage:'denied',credits:'unknown',costs:'unknown'},traffic:{start:midnight,end:now,
      account:{requests:75,errors:1,subrequests:22},dashboard:{requests:12,errors:0,subrequests:4}}};
  const amounts={gross_amount:.48,discount_amount:.48,net_amount:0};
  const summary={schema_version:1,source:'github_usage_summary',scope:'personal_account',amounts_reconcile:true,account:'fixture-user',
    period:'2026-04',collected_at:'2026-04-18T12:00:00.000Z',currency:null,...amounts,
    groups:[{product:'Actions',sku:'linux-example',unit_type:'minutes',quantity:60,...amounts}]};
  const month={expected_account:'fixture-user',expected_period:'2026-04',expires_at_unix:now+900,verified_monthly_summary:summary};
  await page.route('**/api/v1/dashboard',r=>r.fulfill({headers:{'cache-control':'private, no-store'},
    json:r.request().headers()['x-infra-view']==='finops-v1'?{inventory,github_billing_view:month}:inventory}));
  let missing=false;
  const days=Array.from({length:7},(_,i)=>[midnight-(7-i)*day,1000+i*120,24+i,i+3]);
  await page.route('**/api/v1/storage',r=>r.fulfill({json:missing?{status:'unknown',reason:'incomplete_days'}:{status:'observed',days}}));
  await page.route('**/api/v1/audit',r=>r.fulfill({json:[{node:'thinkpad-e480',trace:'a'.repeat(32),
    action:'sample',code:'accepted',observed:now-120,sent:now-110,version:1,target:1,elapsed_ms:4}]}));
  for(const [width,theme] of [[1220,'light'],[1220,'dark'],[390,'light'],[390,'dark']] as const){
    await page.setViewportSize({width,height:width===390?844:900});
    for(const route of ['finops','activity']){
      await page.goto('/'+route+'/');
      await page.getByLabel('Theme').selectOption(theme);
      if(route==='finops'){
        await expect(page.getByRole('row',{name:/Subscriptions returned by Cloudflare API 5/})).toBeVisible();
        const region=page.getByRole('region',{name:'Storage analytics'});
        await expect(region).toContainText('9,520');
        await expect(region).toContainText('2026-04-11 – 2026-04-17 UTC');
        await expect(page.getByRole('region',{name:'Monthly account usage'})).toContainText('2026-04');
      }else{
        await expect(page.getByRole('region',{name:'Agent audit log'})).toContainText('Mac and VPS send machine samples, not audit events');
        await expect(page.locator('summary').filter({hasText:'accepted'})).toBeVisible();
      }
      expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
      if(process.env.INFRA_TEST_CAPTURE)
        await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'-'+route+'-'+width+'-'+theme+'.png',fullPage:true});
    }
  }
  missing=true;
  await page.goto('/finops/');
  const storage=page.getByRole('region',{name:'Storage analytics'});
  await expect(storage).toContainText('Unknown · A complete day is missing');
  await expect(storage).not.toContainText('9,520');
});
