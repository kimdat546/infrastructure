// Route-level fixtures only. Optional screenshots of the actual private Svelte pages, never a signed-in account.
import {test,expect} from '@playwright/test';

test('fixture owner overview and detail pages are legible and accessible',async({page,context})=>{
  test.setTimeout(120000);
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
  let healthy=true,single=false;
  await page.route('**/api/v1/services',r=>r.fulfill({json:{observed_unix:now,actions:{private_minutes:healthy?120:1880,compute_used_usd:healthy?0.72:16.92,compute_included_usd:18},ci:{state:healthy?'success':'failure',finished_unix:now-300},backup:{last_success_unix:now-(healthy?3600:97*3600)},expiries:[{id:'hosting',date:healthy?'2027-08-18':'2026-04-28'},{id:'vps',date:'2027-11-29'}]}}));
  const days=Array.from({length:7},(_,i)=>[midnight-(7-i)*day,1000+i*120,24+i,i+3]);
  await page.route('**/api/v1/storage',r=>r.fulfill({json:{status:'observed',days}}));
  const event={node:'thinkpad-e480',trace:'a'.repeat(32),action:'sample',code:'accepted',observed:now-120,sent:now-110,version:1,target:1,elapsed_ms:4};
  await page.route('**/api/v1/audit',r=>r.fulfill({json:healthy?[event]:[event,{...event,trace:'b'.repeat(32),code:'recovered',action:'rollback',observed:now-600}]}));
  const latest={schema:2,cpu_bp:1250,memory_bytes:[8000000000,3000000000],root_bytes:[40000000000,19000000000],
    uptime_s:64000,swap_bytes:null,load_x100:null,network_bps:null,psi_bp:null,mem_pressure:null,thermal:null,temp_dc:null,cpu_limit_pct:null};
  const ids=['mac','thinkpad-e480','vps'] as const;
  const samples=()=>[
    {...latest,node:ids[0],observed:now-121,mem_pressure:'normal',thermal:healthy?'nominal':'serious',root_bytes:[40000000000,single?4800000000:healthy?19000000000:1300000000]},
    {...latest,node:ids[1],observed:now-110,cpu_bp:2340,memory_bytes:[8000000000,1800000000],temp_dc:healthy?425:912,psi_bp:{cpu:null,memory:[0,healthy?999:1000,0,0,0,0],io:null}},
    {...latest,node:ids[2],observed:now-(healthy?120:1320),cpu_bp:780,memory_bytes:[4000000000,healthy?1400000000:400000000],psi_bp:healthy?{cpu:null,memory:[0,0,0,0,0,0],io:null}:null}];
  await page.route('**/api/v1/machines',r=>r.fulfill({json:samples()}));
  let historyCalls=0;
  const rows=()=>samples().flatMap((sample,h)=>Array.from({length:60},(_,i)=>({
    node:sample.node,hour:now-i*3600,samples:10,
    cpu_bp:i===0?sample.cpu_bp:i===3?0:Math.max(0,sample.cpu_bp+Math.round(630*Math.sin(i))),
    memory_used:i===0?sample.memory_bytes[0]-sample.memory_bytes[1]:Math.round(sample.memory_bytes[0]*(.45+.06*Math.cos(i))),
    memory_total:sample.memory_bytes[0],
    root_used:i===0?sample.root_bytes[0]-sample.root_bytes[1]:Math.round((sample.root_bytes[0]-sample.root_bytes[1])*(1-i/300)),
    root_total:sample.root_bytes[0],
    temp_dc_max:sample.node!=='thinkpad-e480'?null:i===0?sample.temp_dc:Math.round(sample.temp_dc!+40*Math.sin(i)),
    rx_bps:null,tx_bps:null,load1_x100:null,swap_used:null,swap_total:null,
    psi_cpu_bp:null,psi_memory_bp:null,psi_memory_full_bp:null,psi_io_bp:null,mem_pressure_max:null,
    thermal_max:sample.node==='mac'?(i===0?(sample.thermal==='serious'?2:0):[0,0,1,1,2,1,0,0][i%8]):null,cpu_limit_min:null
  })).filter(r=>r.hour!==now-5*3600&&r.hour!==now-7*3600));
  await page.route('**/api/v1/machine-history',r=>{historyCalls++;return r.fulfill({json:rows()});});
  for(const [width,theme] of [[1280,'light'],[1280,'dark'],[390,'light'],[390,'dark']] as const){
    await page.setViewportSize({width,height:width===390?844:900});
    await page.emulateMedia({colorScheme:theme});
    for(const scenario of ['healthy','single','warning','mac','thinkpad'] as const){
      single=scenario==='single';healthy=scenario==='healthy'||single;
      inventory.traffic.account.errors=healthy?0:5520;
      inventory.traffic.account.requests=healthy?1500:92000;
      (inventory as typeof inventory & {reference:{threshold_pct:number|null}}).reference.threshold_pct=healthy?null:90;
      const path=scenario==='mac'?'/machines/mac/':scenario==='thinkpad'?'/machines/thinkpad-e480/':'/';
      await page.goto(path);
      const heading=scenario==='healthy'?'Mọi thứ ổn':scenario==='warning'?/việc cần xử lý, \d+ cảnh báo$/:single?'1 cảnh báo':scenario==='mac'?'Mac':'ThinkPad E480';
      await expect(page.getByRole('heading',{level:1,name:heading,exact:true})).toBeVisible();
      await expect(page.getByRole('navigation')).toHaveCount(0);
      expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
      if(scenario==='healthy'){
        await expect(page.getByRole('link',{name:/Mac/})).toBeVisible();
        await expect(page.getByText('Backup Vaultwarden',{exact:true})).toBeVisible();
        await expect(page.getByText(/Actions private 120 phút/).first()).toBeVisible();
      }else if(scenario==='single'){
        await expect(page.locator('.issue-group h2')).toHaveCount(0);
        await expect(page.getByRole('list',{name:'Cảnh báo',exact:true})).toBeVisible();
        await expect(page.locator('.issue-group li')).toHaveText(['Mac: Disk 88%, còn 4,8 GB']);
      }else if(scenario==='warning'){
        await expect(page.locator('.issue-group h2')).toHaveText(['Cần xử lý','Cảnh báo']);
        await expect(page.locator('.issue-group li .badge')).toHaveCount(0);
        if(width===390){
          const meter=page.locator('.machine .metric[data-level=danger] b').first();
          expect(await meter.evaluate(el=>el.scrollWidth<=el.clientWidth)).toBe(true);
          await expect(meter.locator('.severity-short')).toBeVisible();
        }
        await expect(page.getByText(/Mac: Disk 96[,.]8/).first()).toBeVisible();
        await expect(page.getByText(/5[.,]520 lỗi/).first()).toBeVisible();
        await expect(page.getByText(/94%/).first()).toBeVisible();
        await expect(page.getByText(/Actions private 1[.,]880 phút/).first()).toBeVisible();
      }else{
        await expect(page.getByRole('link',{name:'Về tổng quan'})).toBeVisible();
        await expect(page.getByRole('button',{name:'7 ngày'})).toBeVisible();
        await page.getByRole('button',{name:'7 ngày'}).focus();
        await page.keyboard.press('Enter');
        await page.getByRole('button',{name:'24 giờ'}).click();
      }
      if(scenario==='mac'||scenario==='thinkpad'){await expect(page.locator('[data-series]').first()).toBeVisible();await expect(page.getByRole('slider').first()).toBeVisible();await page.getByRole('slider').first().focus();await page.keyboard.press('ArrowLeft');await page.keyboard.press('End');
        const machine=scenario==='mac'?'mac':'thinkpad-e480';
        const current=samples().find(m=>m.node===machine)!;
        await expect(page.locator('.detail .meters .metric')).toHaveCount(4);
        if(scenario==='mac')await expect(page.locator('[data-series="mac:Temperature"] .axis span')).toHaveText(['Quá nóng','Nóng','Hơi ấm','Bình thường']);
        const percent=(x:number)=>x.toLocaleString('vi-VN',{maximumFractionDigits:1})+'%';
        for(const [metric,value] of [['CPU',percent(current.cpu_bp/100)],['RAM',percent(100*(1-current.memory_bytes[1]/current.memory_bytes[0]))],['Disk',percent(100*(1-current.root_bytes[1]/current.root_bytes[0]))],['Temperature',machine==='mac'?'Nóng':'91,2 °C']] as const){
          await expect(page.locator('[data-series="'+machine+':'+metric+'"]').locator('strong').first()).toHaveText(value);
        }
        await page.evaluate(()=>{(document.activeElement as HTMLElement|null)?.blur()});
}
      if(process.env.INFRA_TEST_CAPTURE)await page.screenshot({path:process.env.INFRA_TEST_CAPTURE+'/'+scenario+'-'+width+'-'+theme+'.png',fullPage:true,animations:'disabled'});
    }
  }
  expect(historyCalls).toBeGreaterThan(0);
  await page.goto('/');
  const themeButton=page.getByRole('button',{name:/Chuyển sang giao diện/});
  await themeButton.focus();await page.keyboard.press('Enter');
  const theme=await page.locator('html').getAttribute('data-theme');
  await page.reload();await expect(page.locator('html')).toHaveAttribute('data-theme',theme!);
});
