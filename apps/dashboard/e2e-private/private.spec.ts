import {test,expect,type Page} from '@playwright/test';
const snapshot={schema_version:1,source:'unconnected',observed_at_utc:null,sections:['overview','compute','machines','projects','network','finops','activity','policies'].map(id=>({id,status:'not_connected',records:null})),policy:{incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false}};
const dashboard='**/api/v1/dashboard';
async function freezeTime(page:Page){
  await page.clock.install({time:new Date('2026-01-01T12:00:00Z')});
  await page.clock.pauseAt(new Date('2026-01-01T12:01:00Z'));
}

test('one delayed retry can recover, repeated temporary errors stop after two reads',async({page})=>{
  await freezeTime(page);
  const statuses=[503,200,502,504];
  let reads=0;
  await page.route(dashboard,r=>{
    expect(r.request().headers().accept).toBe('application/vnd.infra.inventory.v6+json');
    return r.fulfill({status:statuses[reads++],json:snapshot});
  });
  await page.goto('/');
  const refresh=page.getByRole('button',{name:'Refresh evidence'});
  const ready=page.getByText('Authenticated read-only API');
  await expect(page.getByText(/Retrying once/)).toBeVisible();
  await expect(refresh).toBeDisabled();
  await page.clock.fastForward(999);
  expect(reads).toBe(1);
  await page.clock.fastForward(1);
  await expect(ready).toBeVisible();
  await refresh.click();
  await expect(page.getByText(/Retrying once/)).toBeVisible();
  await expect(ready).toHaveCount(0);
  await page.clock.fastForward(1000);
  await expect(page.getByRole('alert')).toContainText('The API returned an error');
  await page.clock.fastForward(31_000);
  expect(reads).toBe(4);
});

test('a retry shares the original deadline and a hanging request is aborted',async({page})=>{
  await freezeTime(page);
  let reads=0;
  await page.route(dashboard,r=>{
    if(++reads===1)return r.fulfill({status:503});
    // Leave the second request pending until the UI cancels it.
  });
  await page.goto('/');
  await expect(page.getByText(/Retrying once/)).toBeVisible();
  await page.clock.fastForward(1000);
  await expect.poll(()=>reads).toBe(2);
  const cancelled=page.waitForEvent('requestfailed',r=>r.url().endsWith('/api/v1/dashboard'));
  await page.clock.fastForward(28_999);
  await expect(page.getByRole('button',{name:'Refresh evidence'})).toBeDisabled();
  await page.clock.fastForward(1);
  await expect(page.getByRole('alert')).toContainText('timed out');
  await cancelled;
  expect(reads).toBe(2);
});

test('navigation during backoff cancels the old retry and pagehide purges restored evidence',async({page})=>{
  await freezeTime(page);
  let reads=0;
  await page.route(dashboard,r=>r.fulfill({status:[503,200,403][reads++],json:snapshot}));
  await page.goto('/');
  await expect(page.getByText(/Retrying once/)).toBeVisible();
  await page.getByRole('navigation').getByRole('link',{name:'Resources'}).click();
  // SvelteKit yields a frame before link navigation. Stay inside the retry delay.
  await page.clock.runFor(120);
  const ready=page.getByText('Authenticated read-only API');
  await expect(ready).toBeVisible();
  await page.clock.fastForward(31_000);
  expect(reads).toBe(2);
  await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pagehide',{persisted:true})));
  await expect(ready).toHaveCount(0);
  await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true})));
  await expect(page.getByRole('alert')).toContainText('Access denied');
  await expect(ready).toHaveCount(0);
  expect(reads).toBe(3);
});

test('a pending read is not duplicated and a late 503 leaves no room for a retry',async({page})=>{
  await freezeTime(page);
  let reads=0;
  const gate=Promise.withResolvers<void>();
  await page.route(dashboard,async r=>{
    reads++;
    await gate.promise;
    await r.fulfill({status:503});
  });
  await page.goto('/');
  await expect.poll(()=>reads).toBe(1);
  await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true})));
  await page.clock.fastForward(25_000);
  await expect(page.getByText(/Waiting for provider data/)).toBeVisible();
  gate.resolve();
  await expect(page.getByRole('alert')).toContainText('The API returned an error');
  expect(reads).toBe(1);
});

test('denials, redirects, ambiguous network failures, invalid data and Retry-After never retry',async({page})=>{
  await freezeTime(page);
  let reads=0,logins=0;
  await page.route('**/login',r=>{logins++;return r.fulfill({body:'login'});});
  await page.route(dashboard,r=>{
    switch(++reads){
      case 1:return r.fulfill({json:snapshot});
      case 2:return r.fulfill({status:401});
      case 3:return r.fulfill({status:403});
      case 4:return r.fulfill({status:302,headers:{location:'/login'}});
      case 5:return r.abort('failed');
      case 6:return r.fulfill({json:{schema_version:6}});
      case 7:return r.fulfill({status:503,headers:{'retry-after':'120'}});
      default:return r.fulfill({status:429});
    }
  });
  await page.goto('/');
  const ready=page.getByText('Authenticated read-only API');
  await expect(ready).toBeVisible();
  const messages=['Access denied','Access denied','Check your connection','Check your connection',
    'Invalid API response','The API returned an error','The API returned an error'];
  for(const [i,message] of messages.entries()){
    await page.getByRole('button',{name:'Refresh evidence'}).click();
    await expect(page.getByRole('alert')).toContainText(message);
    await expect(ready).toHaveCount(0);
    await page.clock.fastForward(31_000);
    expect(reads).toBe(i+2);
  }
  expect(logins).toBe(0);
});

test('private build uses API on all routes without synthetic fallback',async({page})=>{
  await page.route('**/api/v1/dashboard',r=>r.fulfill({json:snapshot}));
  await page.goto('/');
  for(const name of ['Overview','Machines','Resources','FinOps','Activity']){
    await page.getByRole('navigation').getByRole('link',{name,exact:true}).click();
    await expect(page.getByRole('heading',{name,exact:true})).toBeVisible();
    await expect(page.getByText('Authenticated read-only API')).toBeVisible();
    await expect(page.locator('footer')).toContainText('Read-only · Jobs disabled');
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
  await page.goto('/resources/');
  await expect(page.getByRole('table',{name:'Resources evidence'})).toBeVisible();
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
    await expect(page.getByRole('table',{name:'Resources evidence'})).toHaveCount(0);
  }
});

test('unconnected native v1 does not fetch unsupported supplemental routes',async({page})=>{
  let other=0;
  await page.route('**/api/v1/**',r=>{
    if(r.request().url().endsWith('/dashboard'))return r.fulfill({json:snapshot});
    other++;return r.fulfill({status:404});
  });
  for(const route of ['/','/machines/','/activity/','/finops/','/resources/']){
    await page.goto(route);
    await expect(page.getByText('Authenticated read-only API')).toBeVisible();
    await expect(page.locator('input[type=file]')).toHaveCount(0);
  }
  expect(other).toBe(0);
});

test('FinOps keeps monthly billing owner-bound, legible on mobile, and purges it on expiry or denial',async({page})=>{
  const now=new Date('2024-04-18T12:00:00.000Z');
  await page.clock.install({time:now});
  await page.setViewportSize({width:390,height:844});
  const report={schema_version:1,source:'github_usage_summary',scope:'personal_account',amounts_reconcile:true,account:'fixture-user',
    period:'2024-04',collected_at:'2024-04-16T12:00:00.000Z',currency:null,
    gross_amount:.31,discount_amount:.31,net_amount:0,groups:[{product:'Actions',sku:'runner-example',unit_type:'minutes',
      quantity:8,gross_amount:.31,discount_amount:.31,net_amount:0}]};
  const inventory={schema_version:2,source:'cloudflare_inventory',observed_unix:Math.floor(now.getTime()/1000),
    stale:true,policy:snapshot.policy,counts:{workers:null,pages:null,d1:null,r2:null,zones:null,access:null,tunnels:null}};
  const exp=Math.floor(now.getTime()/1000)+180;
  let account='fixture-user',deny=false;
  await page.route('**/api/v1/storage',r=>r.fulfill({contentType:'application/json',body:'null'}));
  await page.route('**/api/v1/dashboard',r=>{
    expect(r.request().headers()['x-infra-view']).toBe('finops-v1');
    return deny?r.fulfill({status:403,json:{error:'denied'}}):r.fulfill({headers:{'cache-control':'private, no-store'},
      json:{inventory,github_billing_view:{expected_account:account,expected_period:'2024-04',expires_at_unix:exp,
        verified_monthly_summary:report}}});
  });
  await page.goto('/finops/');
  const panel=page.getByRole('region',{name:'Monthly account usage'});
  await expect(panel).toContainText('Stale at refresh (24h+)');
  await expect(panel.locator('dd')).toHaveText(['0.31','0.31','0']);
  const details=panel.getByText('Usage by SKU (1)',{exact:true});
  await details.focus();await page.keyboard.press('Enter');
  const table=panel.getByRole('table');
  await expect(table.getByRole('row',{name:/Actions runner-example 8 minutes/})).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(panel.getByRole('region',{name:'Scrollable SKU breakdown'})).toBeFocused();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
  // No raw names in DOM, no retention after a changed owner binding or rejected refresh.
  account='other-fixture';await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(panel.locator('dd')).toHaveText(['Unknown','Unknown','Unknown']);
  await expect(page.getByText('fixture-user',{exact:true})).toHaveCount(0);
  account='fixture-user';await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(panel.locator('dd').last()).toHaveText('0');
  await page.clock.fastForward(181_000);
  await expect(page.getByRole('alert')).toContainText('Access denied');
  await expect(panel).toHaveCount(0);
  deny=true;await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(page.getByRole('alert')).toContainText('Access denied');
  await expect(page.getByText('Synthetic preview only')).toHaveCount(0);
});
