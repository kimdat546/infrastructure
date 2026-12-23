// Route-level fixtures only. Optional screenshots of the actual private Svelte pages, never a signed-in account.
import {test,expect} from '@playwright/test';

test('five owner pages distinguish current, missing and hourly evidence on mobile and desktop',async({page})=>{
  test.setTimeout(60000);
  const now=Date.parse('2026-04-18T12:00:00Z')/1000,day=86400,midnight=now-now%day;
  await page.clock.setFixedTime(new Date(now*1000));
  const policy={incremental_cash_target_usd:0,actual_invoice_usd:null,quota_baseline_complete:false,new_jobs_allowed:false};
  const inventory={schema_version:6,source:'provider_inventory',observed_unix:now,stale:false,policy,
    counts:{workers:2,pages:1,d1:3,r2:1,zones:4,access:2,tunnels:0},
    github:{public:2,private:1,total:3,archived:0},vercel:{projects:null,ready:null,failed:null,missing:null,other:null},
    billing:{subscriptions:5,usage:'denied',credits:'unknown',costs:'unknown'},traffic:{start:midnight,end:now,
      account:{requests:75,errors:1,subrequests:22},dashboard:{requests:12,errors:0,subrequests:4}}};
  Object.assign(inventory,{days:Array.from({length:30},(_,i)=>[midnight-(30-i)*day,230+i*9,i%3,18]),
    reference:{basis:'owner_reported_workers_free',daily_requests:100000,reset_unix:midnight+day,threshold_pct:null,verified_remaining:null,window_closed:false}});
  const amounts={gross_amount:.48,discount_amount:.48,net_amount:0};
  const summary={schema_version:1,source:'github_usage_summary',scope:'personal_account',amounts_reconcile:true,account:'fixture-user',
    period:'2026-04',collected_at:'2026-04-18T12:00:00.000Z',currency:null,...amounts,
    groups:[{product:'Actions',sku:'linux-example',unit_type:'minutes',quantity:60,...amounts}]};
  const month={expected_account:'fixture-user',expected_period:'2026-04',expires_at_unix:now+900,verified_monthly_summary:summary};
  await page.route('**/api/v1/dashboard',r=>r.fulfill({headers:{'cache-control':'private, no-store'},
    json:r.request().headers()['x-infra-view']==='finops-v1'?{inventory,github_billing_view:month}:inventory}));
  let missing=false,healthy=false;
  const days=Array.from({length:7},(_,i)=>[midnight-(7-i)*day,1000+i*120,24+i,i+3]);
  await page.route('**/api/v1/storage',r=>r.fulfill({json:missing?{status:'unknown',reason:'incomplete_days'}:{status:'observed',days}}));
  const event={node:'thinkpad-e480',trace:'a'.repeat(32),action:'sample',code:'accepted',observed:now-120,sent:now-110,version:1,target:1,elapsed_ms:4};
  await page.route('**/api/v1/audit',r=>r.fulfill({json:[event,{...event,trace:'b'.repeat(32),code:'recovered',action:'rollback',observed:now-600}]}));
  const latest={schema:2,cpu_bp:1250,memory_bytes:[8000000000,3000000000],root_bytes:[40000000000,19000000000],
    uptime_s:64000,swap_bytes:null,load_x100:null,network_bps:null,psi_bp:null,mem_pressure:null,thermal:null,temp_dc:null,cpu_limit_pct:null};
  const ids=['mac','thinkpad-e480','vps'] as const;
  await page.route('**/api/v1/machines',r=>r.fulfill({json:[
    {...latest,node:ids[0],observed:now-121,mem_pressure:'normal',thermal:'nominal'},
    {...latest,node:ids[1],observed:now-110,temp_dc:425,psi_bp:{cpu:null,memory:[0,healthy?999:1000,0,0,0,0],io:null}},
    {...latest,node:ids[2],observed:now-(healthy?120:1320),memory_bytes:[4000000000,healthy?1400000000:400000000],psi_bp:healthy?{cpu:null,memory:[0,0,0,0,0,0],io:null}:null}]}));
  let historyCalls=0,mode:'ok'|'fail'|'empty'='ok';
  const rows=ids.flatMap((node,h)=>Array.from({length:60},(_,i)=>({node,hour:now-i*3600,samples:10,
    cpu_bp:i===3?0:1200+h*300+Math.round(630*Math.cos(i)),memory_used:420+i%20,memory_total:800,root_used:62+h,root_total:100,
    temp_dc_max:node!=='thinkpad-e480'?null:420+Math.round(40*Math.sin(i)),rx_bps:null,tx_bps:null,load1_x100:null,swap_used:null,swap_total:null,
    psi_cpu_bp:null,psi_memory_bp:null,psi_memory_full_bp:null,psi_io_bp:null,mem_pressure_max:null,thermal_max:null,cpu_limit_min:null})).filter((_,i)=>i!==5&&i!==7));
  await page.route('**/api/v1/machine-history',r=>{historyCalls++;return mode==='fail'?r.fulfill({status:503}):r.fulfill({json:mode==='empty'?[]:rows});});
  for(const [width,theme] of [[1280,'light'],[1280,'dark'],[390,'light'],[390,'dark']] as const){
    await page.setViewportSize({width,height:width===390?844:900});
    for(const route of ['overview','machines','resources','finops','activity']){
      const before=historyCalls;
      await page.goto(route==='overview'?'/':'/'+route+'/');
      await page.getByLabel('Theme').selectOption(theme);
      await expect(page.getByRole('navigation').getByRole('link')).toHaveCount(5);
      if(route==='overview'){
        const warnings=page.getByRole('region',{name:'Needs attention'});
        await expect(warnings).toContainText('No recent sample');await expect(warnings).toContainText('RAM used ≥85%');
        await expect(warnings).toContainText('Memory pressure: some avg60 10%');
        await expect(warnings).toContainText('no reading is expected');await expect(warnings).toContainText('Worker errors');
        await expect(warnings).toContainText('VPS (Memory pressure)');
        await expect(page.getByRole('region',{name:'Workers history'})).toHaveCount(0);
      }else if(route==='machines'){
        const h=page.getByRole('region',{name:'Machine history'});
        const cpu=h.locator('[data-series="mac:CPU"]');
        await expect(cpu).toHaveAttribute('data-observed','22');
        await expect(cpu).toContainText('Latest: 18.3%');
        // Missing slots 16 and 18 must separate the singleton at 17 from both runs.
        await expect(cpu.locator('line[data-from="14"][data-to="15"]')).toHaveCount(1);
        await expect(cpu.locator('line[data-from="19"][data-to="20"]')).toHaveCount(1);
        for(const i of [15,16,17,18])await expect(cpu.locator('line[data-from="'+i+'"]')).toHaveCount(0);
        await expect(cpu.locator('line:not([vector-effect="non-scaling-stroke"])')).toHaveCount(0);
        await expect(cpu.locator('circle[data-slot="18"]')).toHaveCount(0);
        await expect(cpu.locator('circle[data-slot="17"]')).toHaveCount(1);
        const detail=page.getByRole('region',{name:'Machine telemetry'});
        const dot=await cpu.locator('circle[data-slot="17"]').boundingBox();expect(dot?.width).toBe(dot?.height);
        await expect(detail).toContainText('Stale');await expect(detail).toContainText('no reading is expected');
        await expect(detail.locator('article').filter({hasText:'ThinkPad E480'}).locator('p.warn')).toContainText('memory 10%');
        await expect(page.locator('input[type=file]')).toHaveCount(0);
        await h.getByRole('button',{name:'7d'}).focus();await page.keyboard.press('Enter');
        await expect(cpu).toHaveAttribute('data-observed','58');
        await h.getByRole('button',{name:'24h'}).click();
      }else if(route==='resources'){
        await expect(page.getByRole('row',{name:/D1 databases 3/})).toBeVisible();
        await expect(page.getByRole('row',{name:/Vercel/})).toHaveCount(0);
      }else if(route==='finops'){
        await expect(page.getByRole('row',{name:/Subscriptions returned by Cloudflare API 5/})).toBeVisible();
        const region=page.getByRole('region',{name:'Storage analytics'});
        await expect(region).toContainText('9,520');
        await expect(region).toContainText('2026-04-11 – 2026-04-17 UTC');
        await expect(page.getByRole('region',{name:'Monthly account usage'})).toContainText('2026-04');
        await expect(page.getByRole('region',{name:'Workers history'})).toBeVisible();
      }else{
        const audit=page.getByRole('region',{name:'Agent audit log'});
        await expect(audit).toContainText('Mac and VPS send machine samples, not audit events');
        const summaries=audit.locator('summary:visible');
        await expect(summaries.first()).toContainText('recovered');await expect(summaries.nth(1)).toContainText('Accepted samples (1)');
        await expect(audit).toContainText('ICT');await expect(audit).toContainText('10m ago');
      }
      expect(historyCalls-before).toBe(route==='machines'?1:0);
      expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
      if(process.env.INFRA_TEST_CAPTURE)await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'-'+route+'-'+width+'-'+theme+'.png',fullPage:true});
    }
  }
  healthy=true;inventory.traffic.account.errors=0;await page.goto('/');
  const complete=page.getByRole('region',{name:'Needs attention'});
  await expect(complete).toContainText('No issues detected');
  await expect(complete).toContainText('no reading is expected');await expect(complete).not.toContainText('Coverage is incomplete');
  mode='fail';await page.goto('/machines/');const machine=page.getByRole('region',{name:'Machine telemetry'});
  await expect(page.getByText('Machine history unavailable.',{exact:false})).toBeVisible();await expect(machine).toContainText('12.5%');
  const before=historyCalls;mode='empty';await page.getByRole('button',{name:'Refresh evidence'}).click();
  await expect(page.getByText('No hourly samples received for any machine.')).toBeVisible();await expect(machine).toContainText('12.5%');expect(historyCalls-before).toBe(1);
  for(const [old,to] of [['/projects/','/resources/'],['/network/','/resources/'],['/compute/','/resources/'],['/policies/','/']]){
    await page.goto(old);await expect.poll(()=>new URL(page.url()).pathname).toBe(to);
    await expect(page.getByRole('heading',{level:1,name:to==='/'?'Overview':'Resources'})).toBeVisible();
  }
  missing=true;
  await page.goto('/finops/');
  const storage=page.getByRole('region',{name:'Storage analytics'});
  await expect(storage).toContainText('Unknown · A complete day is missing');
  await expect(storage).not.toContainText('9,520');
});
