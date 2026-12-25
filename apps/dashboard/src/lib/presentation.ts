import {machineSignals,roster,names} from './dashboard-health';
import {reading,type Host,type Sample} from './machine';
import type {Audit} from './audit';
import type {OverviewData} from './overview-data';

export const unknown='Chưa rõ';
export const num=(n:number)=>n.toLocaleString('vi-VN',{maximumFractionDigits:1});
export const dollars=(n:number|null|undefined)=>n==null?unknown:n>0&&n<.01?'dưới $0,01':'$'+n.toLocaleString('vi-VN',{maximumFractionDigits:2});
export const gb=(n:number)=>num(n/1e9)+' GB';
export const when=(t:number)=>new Intl.DateTimeFormat('vi-VN',{timeZone:'Asia/Ho_Chi_Minh',hour:'2-digit',minute:'2-digit',day:'2-digit',month:'2-digit',year:'numeric',hourCycle:'h23'}).format(t*1000)+' ICT';
export function ago(t:number,now:number){
 const d=Math.floor(now-t);return d<0?'giờ mẫu vượt đồng hồ':d<60?'vừa xong':d<3600?Math.floor(d/60)+' phút trước':d<86400?Math.floor(d/3600)+' giờ trước':Math.floor(d/86400)+' ngày trước';
}
export type Level='ok'|'warn'|'danger'|'unknown';
export const levelLabel:Record<Level,string>={ok:'Bình thường',warn:'Cảnh báo',danger:'Cần xử lý',unknown};
export const heat={nominal:'Bình thường',fair:'Hơi ấm',serious:'Nóng',critical:'Quá nóng'};
type Issue={level:Level;text:string};
export function machineCard(id:Host,samples:Sample[]|null,now:number){
 const s=samples?.find(x=>x.node===id),r=s&&s.observed<=now?reading(s):null;
 const h=r?machineSignals(r,now):null,online=r?!h!.stale:null;
 const issues:Issue[]=[];
 const add=(level:Level,text:string)=>issues.push({level,text:names[id]+': '+text});
 if(!r)add('unknown',s?'giờ mẫu vượt đồng hồ':'chưa có mẫu');
 else if(!online)add('danger','mất tín hiệu '+Math.floor((now-r.observed)/60)+' phút');
 const metric=(name:string,value:number|null,free:number|null,status:Level)=>{
   if(r&&value===null)add('unknown',name+' chưa rõ');
   if(status==='warn'||status==='danger')add(status,name+' '+num(value!)+'%, còn '+gb(free!));
   return {name,value,free,level:status};
 };
 function capacity(name:string,p:[number,number]|null|undefined){
  if(!p)return metric(name,null,null,'unknown');
  const n=BigInt(p[0]-p[1])*100n,total=BigInt(p[0]);return metric(name,100*(1-p[1]/p[0]),p[1],n>=total*95n?'danger':n>=total*85n?'warn':'ok');
 }
 const metrics=[metric('CPU',r?.cpu_bp!=null?r.cpu_bp/100:null,null,r?.cpu_bp!=null?'ok':'unknown'),capacity('RAM',r?.memory_bytes),capacity('Disk',r?.root_bytes)];
 const temperature=id==='mac'?(r?.thermal?heat[r.thermal]:null):r?.temp_dc!=null?num(r.temp_dc/10)+' °C':null;
 let thermalLevel:Level=temperature===null?'unknown':'ok';
 if(r&&h){
   if(h.thermal){thermalLevel=r.thermal==='critical'||(r.temp_dc??0)>=900?'danger':'warn';add(thermalLevel,'nhiệt: '+temperature)}
   else if(!temperature&&id!=='vps')add('unknown','nhiệt chưa rõ');
   if(h.pressure)add(r.mem_pressure==='critical'?'danger':'warn',r.mem_pressure?'áp lực RAM '+(r.mem_pressure==='critical'?'nghiêm trọng':'cao'):(r.psi_bp!.memory![1]>=1000?'thiếu RAM, tiến trình phải chờ '+num(r.psi_bp!.memory![1]/100)+'% thời gian':'thiếu RAM, có lúc tất cả tiến trình đều phải chờ'));
   else if(id==='mac'?!r.mem_pressure:!r.psi_bp?.memory)add('unknown','áp lực RAM chưa rõ');
   if(h.limited)add('warn','CPU bị giới hạn ở '+r.cpu_limit_pct+'%');
 }
 return {id,name:names[id],r,online,metrics,temperature,thermalLevel,issues};
}
export type Card=ReturnType<typeof machineCard>;
export const audits=(items:Audit[]|null)=>(items??[]).filter(x=>x.node==='thinkpad-e480'&&x.code!=='accepted').sort((a,b)=>b.observed-a.observed);
const reasonVi:Record<Audit['code'],string>={installed:'Đã cập nhật',unhealthy:'Bản cập nhật không đạt kiểm tra',recovered:'Đã quay về phiên bản trước',unavailable:'Không có mẫu hợp lệ',interrupted:'Cập nhật bị gián đoạn',manifest:'Không xác minh được bản phát hành',download:'Tải bản cập nhật thất bại',digest:'Sai checksum',delivery:'Máy nhận chưa xác nhận mẫu',accepted:'Đã nhận',check:'Không đọc được bản phát hành'};
export const auditLabel=(a:Audit)=>reasonVi[a.code]+' · v'+a.version+(a.target!==a.version?' → v'+a.target:'');
export function serviceRows(d:OverviewData,now:number){
 type ServiceLevel=Level|'updating';
 const rows:{name:string,value:string,level:ServiceLevel,link?:string}[]=[],issues:Issue[]=[];
 const row=(name:string,value:string,level:ServiceLevel,link?:string)=>{rows.push({name,value,level,link});if(level!=='ok'&&level!=='updating')issues.push({level,text:name+': '+value})};
 const tier=(n:number):Level=>n>=90?'danger':n>=70?'warn':'ok';
 const s=d.snapshot,sv=d.services,cf='https://dash.cloudflare.com/?to=/:account/dashboards',gh='https://github.com/settings/billing';
 const day=now-now%86400;
 if(s&&'traffic' in s&&!s.stale&&s.traffic.start===day&&s.traffic.end<=now){
   const {requests,errors}=s.traffic.account;
   const severe=errors>=10&&errors*100>=requests*5,warning=errors>=10&&errors*100>=requests;
   const q=tier(requests/1000),level:Level=severe||q==='danger'?'danger':warning||q==='warn'?'warn':'ok';
   row('Cloudflare hôm nay',num(requests)+' / 100.000 requests ('+num(requests/1000)+'%) · '+num(errors)+' lỗi · từ 7:00 ICT',level,cf);
 }else if(s&&'traffic' in s&&s.traffic.start===day-86400&&now-day<75*60){
   row('Cloudflare hôm nay','Chưa có số của ngày mới · từ 7:00 ICT','ok',cf);
 }else row('Cloudflare hôm nay',unknown+' · từ 7:00 ICT','unknown',cf);
 const b=d.billing.state==='ready'&&!d.billing.stale&&now*1000<d.billing.expiresAt?d.billing.summary:null;
 const actions=sv?.actions,min=actions?.private_minutes,used=actions?.compute_used_usd,quota=actions?.compute_included_usd;
 const p=used!=null&&quota!=null&&quota>0?100*used/quota:null;
 const waiting=!b&&d.billingRecheckPending&&d.status==='ready';
 const gaps=[...(!b&&!waiting?['net']:[]),...(min==null?['phút Actions riêng']:[]),...(p===null?['tỷ lệ compute']:[])];
 const billingLevel:ServiceLevel=(b&&b.net_amount>0)||(p!==null&&p>=90)?'danger':p!==null&&p>=70?'warn':gaps.length?'unknown':waiting?'updating':'ok';
 row('GitHub tháng này',(waiting?'Đang cập nhật':'Phải trả '+dollars(b?.net_amount))+' · Actions private '+(min==null?unknown:num(min))+' phút, '+dollars(used)+' / '+dollars(quota)+(p!==null?' ('+num(p)+'%)':' ('+unknown+')'),billingLevel,gh);
 if(gaps.length&&billingLevel!=='unknown')issues.push({level:'unknown',text:'GitHub: chưa rõ '+gaps.join(', ')});
 const last=sv?.backup.last_success_unix;
 row('Backup Vaultwarden',last!=null?ago(last,now):unknown,last==null?'unknown':now-last>96*3600?'danger':'ok');
 const ci=sv?.ci.state,finished=sv?.ci.finished_unix;
 row('CI',ci?({success:'Thành công',running:'Đang chạy',failure:'Thất bại'}[ci]+(finished!=null&&ci!=='running'?' · '+ago(finished,now):'')):unknown,ci==null?'unknown':ci==='failure'?'danger':'ok');
 const today=Math.floor((now+7*3600)/86400);
 const exp=(sv?.expiries??[]).map(x=>({...x,days:Math.floor(Date.parse(x.date+'T00:00:00Z')/86400000)-today})).sort((a,b)=>a.days-b.days);
 const describe=(x:typeof exp[number])=>(x.id==='hosting'?'Hosting':'VPS')+' · '+x.date.split('-').reverse().join('/')+' ('+(x.days<0?'quá '+(-x.days)+' ngày':x.days===0?'hôm nay':(x.days<=30?'sắp hết hạn, còn ':'còn ')+x.days+' ngày')+')';
 if(!exp.length)row('Hạn dịch vụ',unknown,'unknown');
 else {row('Hạn dịch vụ',describe(exp[0]),exp[0].days<=0?'danger':exp[0].days<=30?'warn':'ok');for(const x of exp.slice(1).filter(x=>x.days<=30))issues.push({level:x.days<=0?'danger':'warn',text:describe(x)})}
 return {rows,issues};
}
export function viewModel(d:OverviewData,now:number){
 const cards=roster.map(id=>machineCard(id,d.machines,now)),service=serviceRows(d,now);
 const events=audits(d.events),latest=events.find(x=>x.action!=='sample');
 const auditIssue:Issue|null=d.events===null?{level:'unknown',text:'ThinkPad: nhật ký cập nhật chưa rõ'}:latest&&latest.code!=='installed'?{level:'warn',text:'ThinkPad: '+auditLabel(latest)}:null;
 const rank:Record<Level,number>={danger:0,warn:1,unknown:2,ok:3};
 const issues=[...cards.flatMap(c=>c.issues),...(auditIssue?[auditIssue]:[]),...service.issues].sort((a,b)=>rank[a.level]-rank[b.level]);
 return {cards,service:service.rows,events,auditIssue,issues};
}
