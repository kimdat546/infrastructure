import {test,expect,type Page} from '@playwright/test';
import {demoOverviewData} from '../src/lib/overview-fixture';

const instant=new Date('2026-12-24T12:00:00Z');
async function freeze(page:Page,at=instant){
  await page.clock.install({time:at});
  await page.clock.pauseAt(new Date(at.getTime()+1000));
}
async function fixture(page:Page,opt:{stale?:boolean;at?:Date;missingNet?:'first'|'always'}={}){
  let at=opt.at??instant,data=demoOverviewData(at.getTime());
  let calls=0,mode:'ok'|'deny'|'redirect'|'network'|'bad'|'pending'='ok',release:()=>void=()=>{};
  const gate=Promise.withResolvers<void>();
  await page.route('**/api/v1/**',async r=>{
    const path=new URL(r.request().url()).pathname;
    if(path.endsWith('/dashboard')){
      calls++;
      expect(r.request().headers()['x-infra-view']).toBe('finops-v1');
      expect(r.request().headers()['accept']).toBe('application/vnd.infra.inventory.v6+json');
      if(mode==='network')return r.abort('failed');
      if(mode==='deny')return r.fulfill({status:403,json:{error:'denied'}});
      if(mode==='redirect')return r.fulfill({status:302,headers:{location:'/login'}});
      if(mode==='bad')return r.fulfill({json:{schema_version:6}});
      if(mode==='pending'){release=gate.resolve;await gate.promise;}
      const snapshot=data.snapshot!;
      return r.fulfill({json:{inventory:opt.stale&&'observed_unix' in snapshot?{...snapshot,observed_unix:snapshot.observed_unix-3601,traffic:{
          ...('traffic' in snapshot?snapshot.traffic:{}),end:Math.floor((snapshot.observed_unix-3601)/60)*60}}:snapshot,
        github_billing_view:opt.missingNet==='always'||(opt.missingNet==='first'&&calls===1)?{reason:'provider_unavailable'}:data.billing.state==='ready'?{expected_account:'fixture-user',expected_period:data.billing.summary.period,
          expires_at_unix:Math.floor(at.getTime()/1000)+899,verified_monthly_summary:data.billing.summary}:{reason:'not_configured'}},
        headers:{'cache-control':'private, no-store'}});
    }
    if(path.endsWith('/machines'))return r.fulfill({json:data.machines});
    if(path.endsWith('/services'))return r.fulfill({json:data.services});
    if(path.endsWith('/audit'))return r.fulfill({json:data.events});
    if(path.endsWith('/machine-history'))return r.fulfill({json:data.history});
    return r.fulfill({status:404});
  });
  return {calls:()=>calls,mode:(m:typeof mode)=>{mode=m;},release:()=>release(),renew:(date:Date)=>{at=date;data=demoOverviewData(at.getTime());}};
}
test('visible five-minute refresh preserves old evidence during request and never overlaps',async({page})=>{
  await freeze(page);const f=await fixture(page);
  await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  expect(f.calls()).toBe(1);f.mode('pending');
  await page.clock.fastForward(300_000);
  await expect.poll(f.calls).toBe(2);
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  await page.evaluate(()=>{window.dispatchEvent(new Event('online'));window.dispatchEvent(new Event('online'));});
  expect(f.calls()).toBe(2);
  f.mode('ok');f.release();
  await page.clock.runFor(100);
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
});
test('network loss keeps authorized last reading and online recovery reads immediately',async({page})=>{
  await freeze(page);const f=await fixture(page);await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  f.mode('network');await page.clock.fastForward(300_000);
  await expect(page.getByText(/Đang mất kết nối/)).toBeVisible();
  await expect(page.getByText('Mac',{exact:true})).toBeVisible();
  f.mode('ok');await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await expect.poll(f.calls).toBe(3);
  await expect(page.getByText(/Đang mất kết nối/)).toHaveCount(0);
});
for(const mode of ['deny','redirect'] as const)test('Access '+mode+' clears previous evidence',async({page})=>{
  await freeze(page);const f=await fixture(page);
  await page.goto('/');await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  f.mode(mode);await page.clock.fastForward(300_000);
  await expect(page.getByText(/Phiên truy cập đã hết hạn hoặc bị từ chối/)).toBeVisible();
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toHaveCount(0);
});
test('old provider record has one 30-second recheck',async({page})=>{
  await freeze(page);const f=await fixture(page,{stale:true});await page.goto('/');
  await expect.poll(f.calls).toBe(1);
  await expect(page.getByText(/Đang tải dữ liệu/)).toHaveCount(0);
  await page.clock.fastForward(29_999);expect(f.calls()).toBe(1);
  await page.clock.fastForward(1);await expect.poll(f.calls).toBe(2);
  await page.clock.fastForward(60_000);expect(f.calls()).toBe(2);
});
test('hidden tabs do not poll, returning stale tab reads once immediately',async({page})=>{
  await freeze(page);const f=await fixture(page);await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});
    document.dispatchEvent(new Event('visibilitychange'));});
  await page.clock.fastForward(310_000);expect(f.calls()).toBe(1);
  await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'visible'});
    document.dispatchEvent(new Event('visibilitychange'));});
  await expect.poll(f.calls).toBe(2);
});
test('hidden 20 minutes clears billing alone and resumes without false Access denial',async({page})=>{
  await freeze(page);const f=await fixture(page);await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});
    document.dispatchEvent(new Event('visibilitychange'));});
  await page.clock.fastForward(1_200_000);
  await expect(page.getByText(/Phiên truy cập đã hết hạn hoặc bị từ chối/)).toHaveCount(0);
  await expect(page.locator('.service').filter({hasText:'GitHub tháng này'})).toContainText('Phải trả Chưa rõ');
  await expect(page.getByText('Mac',{exact:true})).toBeVisible();
  expect(f.calls()).toBe(1);
  f.mode('network');
  await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'visible'});
    document.dispatchEvent(new Event('visibilitychange'));});
  await expect.poll(f.calls).toBe(2);
  await expect(page.getByText(/Đang mất kết nối/)).toBeVisible();
  await expect(page.locator('.service').filter({hasText:'GitHub tháng này'})).toContainText('Phải trả Chưa rõ');
  await expect(page.getByText('Mac',{exact:true})).toBeVisible();
  f.renew(new Date(instant.getTime()+1_200_000));f.mode('ok');
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  await expect(page.getByText(/Phiên truy cập đã hết hạn hoặc bị từ chối/)).toHaveCount(0);
  await page.evaluate(()=>window.dispatchEvent(new PageTransitionEvent('pagehide',{persisted:true})));
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toHaveCount(0);
});
test('UTC month rollover while offline invalidates billing alone and retries once when visible',async({page})=>{
  const at=new Date('2026-12-31T23:59:00Z');
  await freeze(page,at);const f=await fixture(page,{at});await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  f.mode('network');await page.clock.fastForward(125_000);
  await expect.poll(f.calls).toBe(2);
  await expect(page.getByText(/Đang mất kết nối/)).toBeVisible();
  await expect(page.locator('.service').filter({hasText:'GitHub tháng này'})).toContainText('Phải trả Chưa rõ');
  await expect(page.getByText('Mac',{exact:true})).toBeVisible();
  await expect(page.getByText(/Phiên truy cập đã hết hạn hoặc bị từ chối/)).toHaveCount(0);
  f.mode('ok');f.renew(new Date(at.getTime()+125_000));
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
});

test('browser lastRead with subsecond precision never reports a future sample',async({page})=>{
  await page.clock.setFixedTime(new Date(instant.getTime()+550));
  await fixture(page);await page.goto('/');
  await expect(page.getByText('Mọi thứ ổn',{exact:true})).toBeVisible();
  await expect(page.locator('.top-end small')).toHaveText('Cập nhật vừa xong');
});
for(const missingNet of ['first','always'] as const)test('stale inventory pending billing reread: '+missingNet,async({page})=>{
  await freeze(page);const f=await fixture(page,{stale:true,missingNet});await page.goto('/');
  const gh=page.locator('.service').filter({hasText:'GitHub tháng này'});
  await expect(gh).toContainText('Đang cập nhật');
  await expect(gh).not.toContainText('Phải trả $0');
  await expect(gh).not.toContainText('Chưa rõ');
  await expect(page.locator('.hero details')).toHaveCount(0);
  await expect(page.getByRole('heading',{level:1})).not.toHaveText('Mọi thứ ổn');
  await page.clock.fastForward(30_000);
  await expect(gh).toContainText(missingNet==='first'?'Phải trả $0':'Phải trả Chưa rõ');
  await expect(gh).not.toContainText('Đang cập nhật');
  await page.clock.fastForward(60_000);expect(f.calls()).toBe(2);
});
