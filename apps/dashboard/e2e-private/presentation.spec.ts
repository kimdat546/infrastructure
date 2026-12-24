import {expect,test} from '@playwright/test';
import {demoOverviewData} from '../src/lib/overview-fixture';
import {dollars,machineCard,serviceRows,viewModel} from '../src/lib/presentation';
import type {SampleV2} from '../src/lib/machine';
const now=Date.UTC(2026,6,15,12)/1000;
const fixture=()=>demoOverviewData(now*1000);
test('Overview never calls absent coverage healthy; genuine zero is valid',()=>{
 const d=fixture(); expect(viewModel(d,now).issues).toEqual([]);
 d.services!.actions.compute_included_usd=null;
 const row=serviceRows(d,now).rows.find(r=>r.name==='GitHub tháng này')!;
 expect(row.level).toBe('unknown');expect(row.value).toContain('Actions private 120 phút');expect(row.value).toContain('(Chưa rõ)');
 d.services=null;expect(viewModel(d,now).issues.filter(i=>i.level==='unknown').length).toBeGreaterThanOrEqual(4);
});
test('85/95% machine thresholds, exact versus late sample, Mac levels and sensorless VPS',()=>{
 const d=fixture(),m=d.machines![0] as SampleV2;
 m.observed=now-900;m.memory_bytes=[100,15];m.root_bytes=[100,5];m.thermal='fair';
 let c=machineCard('mac',d.machines,now);expect(c.online).toBe(true);expect(c.temperature).toBe('Hơi ấm');expect(c.thermalLevel).toBe('ok');
 expect(c.metrics.map(x=>x.level)).toEqual(['ok','warn','danger']);
 m.observed--;m.thermal='critical';c=machineCard('mac',d.machines,now);expect(c.online).toBe(false);expect(c.temperature).toBe('Quá nóng');expect(c.thermalLevel).toBe('danger');
 const t=d.machines![1] as SampleV2;t.temp_dc=800;expect(machineCard('thinkpad-e480',d.machines,now).thermalLevel).toBe('warn');
 t.temp_dc=900;expect(machineCard('thinkpad-e480',d.machines,now).thermalLevel).toBe('danger');
 expect(machineCard('vps',d.machines,now).issues.some(i=>i.text.includes('nhiệt'))).toBe(false);
});
test('UTC/ICT windows, quota, net, backup, CI and expiry thresholds',()=>{
 const d=fixture(),sv=d.services!,s=d.snapshot!;if(!('traffic' in s)||d.billing.state!=='ready')throw Error('fixture');
 const lv=(name:string)=>serviceRows(d,now).rows.find(r=>r.name===name)!.level;
 for(const [n,l] of [[69999,'ok'],[70000,'warn'],[90000,'danger']] as const){s.traffic.account.requests=n;expect(lv('Cloudflare hôm nay')).toBe(l);}
 sv.actions={private_minutes:100000,compute_used_usd:0.69,compute_included_usd:1};expect(lv('GitHub tháng này')).toBe('ok');
 sv.actions.compute_used_usd=.70;expect(lv('GitHub tháng này')).toBe('warn');
 sv.actions.compute_used_usd=.90;expect(lv('GitHub tháng này')).toBe('danger');
 sv.actions.compute_included_usd=0;expect(lv('GitHub tháng này')).toBe('unknown');
 sv.actions={private_minutes:120,compute_used_usd:0,compute_included_usd:10};
 d.billing.summary.net_amount=.01;expect(lv('GitHub tháng này')).toBe('danger');
 sv.backup.last_success_unix=now-96*3600;expect(lv('Backup Vaultwarden')).toBe('ok');
 sv.backup.last_success_unix--;expect(lv('Backup Vaultwarden')).toBe('danger');
 sv.ci.state='failure';expect(lv('CI')).toBe('danger');
 sv.expiries=[{id:'hosting',date:new Date((now+30*86400)*1000).toISOString().slice(0,10)}];expect(lv('Hạn dịch vụ')).toBe('warn');
 s.traffic.start-=86400;expect(lv('Cloudflare hôm nay')).toBe('unknown');
 d.billing.expiresAt=now*1000;expect(lv('GitHub tháng này')).toBe('unknown');
});
test('error severity requires count and ratio; prior-day grace ends at 75 minutes; money stays legible',()=>{
 const start=now-now%86400,d=fixture(),s=d.snapshot!;if(!('traffic' in s))throw Error('fixture');
 const cf=(t=now)=>serviceRows(d,t).rows[0];
 for(const [requests,errors,l] of [[100,9,'ok'],[1001,10,'ok'],[1000,10,'warn'],[201,10,'warn'],[200,10,'danger']] as const){
   s.traffic.account={...s.traffic.account,requests,errors};expect(cf().level).toBe(l);expect(cf().value).toContain(errors+' lỗi');
 }
 s.traffic.start=start-86400;s.traffic.end=start-60;
 expect(cf(start+74*60+59)).toMatchObject({level:'ok',value:'Chưa có số của ngày mới · từ 7:00 ICT'});expect(cf(start+75*60).level).toBe('unknown');
 s.traffic.start-=86400;expect(cf(start).level).toBe('unknown');
 expect([0,.004,7.902,18,null].map(dollars)).toEqual(['$0','dưới $0,01','$7,9','$18','Chưa rõ']);
 const sv=d.services!;sv.actions={private_minutes:120,compute_used_usd:.72,compute_included_usd:18};
 expect(serviceRows(d,now).rows[1].value).toBe('Phải trả $0 · Actions private 120 phút, $0,72 / $18 (4%)');
});
