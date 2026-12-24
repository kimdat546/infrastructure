import {expect,test} from '@playwright/test';
import {demoOverviewData} from '../src/lib/overview-fixture';
import {machineCard,serviceRows,viewModel} from '../src/lib/presentation';
import type {SampleV2} from '../src/lib/machine';
const now=Date.UTC(2026,6,15,12)/1000;
const fixture=()=>demoOverviewData(now*1000);
test('Overview never calls absent coverage healthy; genuine zero is valid',()=>{
 const d=fixture(); expect(viewModel(d,now).issues).toEqual([]);
 d.services!.actions.included_minutes=null;
 const row=serviceRows(d,now).rows.find(r=>r.name==='GitHub tháng này')!;
 expect(row.level).toBe('unknown');expect(row.value).toContain('120 phút Actions riêng / Chưa rõ');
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
 d.billing.summary.net_amount=.01;expect(lv('GitHub tháng này')).toBe('danger');
 sv.backup.last_success_unix=now-96*3600;expect(lv('Backup Vaultwarden')).toBe('ok');
 sv.backup.last_success_unix--;expect(lv('Backup Vaultwarden')).toBe('danger');
 sv.ci.state='failure';expect(lv('CI')).toBe('danger');
 sv.expiries=[{id:'hosting',date:new Date((now+30*86400)*1000).toISOString().slice(0,10)}];expect(lv('Sắp hết hạn')).toBe('warn');
 s.traffic.start-=86400;expect(lv('Cloudflare hôm nay')).toBe('unknown');
 d.billing.expiresAt=now*1000;expect(lv('GitHub tháng này')).toBe('unknown');
});
