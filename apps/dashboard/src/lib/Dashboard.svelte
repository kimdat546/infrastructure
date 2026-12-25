<script lang="ts">
 import {onMount} from 'svelte';
 import type {Host} from './machine';
 import {names} from './dashboard-health';
 import {createOverviewData,initialOverviewData} from './overview-data';
 import {viewModel,when,ago,auditLabel,levelLabel,num,gb,unknown} from './presentation';
 import MachineCard from './MachineCard.svelte';
 import MetricChart from './MetricChart.svelte';
 import type {Metric} from './machine-history';
 let {machine=null}:{machine?:Host|null}=$props();
 const demo=import.meta.env.VITE_INFRA_PRIVATE!=='1';
 let d=$state(initialOverviewData()),now=$state(0),span=$state<24|168>(24),dark=$state(false);
 let preferred:string|null=null;
 function toggle(){dark=!dark;preferred=dark?'dark':'light';setTheme();try{localStorage.setItem('infra-theme',preferred)}catch{}}
 function setTheme(){document.documentElement.dataset.theme=dark?'dark':'light';
 for(const tag of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]'))tag.content=dark?'#302B27':'#FBF7EE';}
 onMount(()=>{
  let alive=true;const clock=()=>{now=Math.floor(Date.now()/1000)};clock();
  const interval=setInterval(clock,15000),media=window.matchMedia('(prefers-color-scheme: dark)');
  try{preferred=localStorage.getItem('infra-theme')}catch{}
  const sync=()=>{dark=preferred==='dark'||preferred!=='light'&&media.matches;setTheme()};sync();media.addEventListener('change',sync);
  let stop:(()=>void)|undefined;
  if(demo)void import('./overview-fixture').then(f=>{if(alive)d=f.demoOverviewData()});
  else stop=createOverviewData(x=>{d=x;clock()},{detail:!!machine}).start();
  return ()=>{alive=false;clearInterval(interval);media.removeEventListener('change',sync);stop?.()};
 });
 const data=$derived(viewModel(d,now)),card=$derived(data.cards.find(c=>c.id===machine));
 const issues=$derived(data.issues.filter(i=>i.level!=='unknown')),gaps=$derived(data.issues.filter(i=>i.level==='unknown'));
 const groups=$derived((['danger','warn'] as const).map(level=>({level,items:issues.filter(i=>i.level===level)})).filter(g=>g.items.length));
 const issueTitle=$derived(groups.map(g=>g.items.length+(g.level==='danger'?' việc cần xử lý':' cảnh báo')).join(', '));
 const updating=$derived(data.service.some(s=>s.level==='updating'));
 const selected=$derived(card?.r??null);
 const metrics:Metric[]=['CPU','RAM','Disk','Temperature'];
</script>
<svelte:head><title>{machine?names[machine]:'Tổng quan'} · Infrastructure</title></svelte:head>
<div class="topbar"><header class="wrap"><div class="brand"><span class="brand-mark" aria-hidden="true">▦</span>Infrastructure</div>
<div class="top-end"><small aria-live="polite">{d.pending&&!d.lastRead?'Đang tải dữ liệu…':d.lastRead?'Cập nhật '+ago(Math.min(Math.floor(d.lastRead/1000),now),now):'Chưa có cập nhật'}</small>
<button class="theme" type="button" aria-label={'Chuyển sang giao diện '+(dark?'sáng':'tối')} onclick={toggle}><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{#if dark}<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>{:else}<path d="M20 15.5A8.5 8.5 0 0 1 8.5 4a8.5 8.5 0 1 0 11.5 11.5Z"/>{/if}</svg></button></div></header></div>
<main class="wrap" id="main">
 {#if machine}<a class="back" href="/">← Về tổng quan</a>{/if}
 {#if d.status==='denied'}<section class="hero alarm" role="alert"><h1>Phiên truy cập đã hết hạn hoặc bị từ chối.</h1><p>Đăng nhập qua Cloudflare Access để xem số liệu.</p><button type="button" onclick={()=>location.reload()}>Đăng nhập lại</button></section>
 {:else if d.status==='loading'&&!d.lastRead}<p class="placeholder" role="status">Đang tải dữ liệu…</p>
 {:else}
 {#if d.status==='offline'}<div class="banner" role="status">Đang mất kết nối. {d.lastRead?'Số liệu gần nhất vẫn được giữ trên trang.':'Chưa có dữ liệu đã tải.'}</div>
 {:else if d.status==='error'}<div class="banner" role="alert">Không đọc được đầy đủ dữ liệu.</div>{/if}
 {#if !card}
 <section class="hero" class:healthy={!issues.length&&!gaps.length&&!updating&&d.status==='ready'} class:alarm={issues.length>0} class:severe={issues[0]?.level==='danger'} class:uncertain={!issues.length&&(gaps.length>0||d.status!=='ready')} aria-labelledby="health-title">
 <div class="hero-icon" aria-hidden="true">{issues.length?'!':gaps.length||d.status!=='ready'?'?':updating?'…':'✓'}</div><div>
 <h1 id="health-title">{issues.length?issueTitle:gaps.length||d.status!=='ready'?'Chưa rõ':updating?'Đang cập nhật':'Mọi thứ ổn'}</h1>
 {#if groups.length}<div class="issue-groups">{#each groups as g}<div class="issue-group" data-level={g.level}>{#if groups.length>1}<h2>{levelLabel[g.level]}</h2>{/if}<ul aria-label={groups.length===1?levelLabel[g.level]:undefined}>{#each g.items as i}<li>{i.text}</li>{/each}</ul></div>{/each}</div>{/if}
 {#if gaps.length}<details><summary>Chưa rõ · {gaps.length} mục</summary><ul>{#each gaps as i}<li>{i.text}</li>{/each}</ul></details>{/if}
 </div></section>
 <div class="overview-columns"><section aria-labelledby="machines-title"><div class="section-head"><h2 id="machines-title">Máy</h2></div>
 <div class="cards">{#each data.cards as m}<MachineCard card={m} {now}/>{/each}</div></section>
 <section aria-labelledby="services-title"><div class="section-head"><h2 id="services-title">Dịch vụ</h2></div>
 <div class="panel services">{#each data.service as s}
 <div class="service"><div>{#if s.link}<a href={s.link}>{s.name} <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M5 3h8v8M3 13 13 3"/></svg></a>{:else}<b>{s.name}</b>{/if}</div><p>{s.value}</p>{#if s.level==='ok'}<span class="service-ok"><span aria-hidden="true" class="dot green"></span><span class="sr-only">Bình thường</span></span>{:else if s.level!=='updating'}<small class="badge" data-level={s.level}>{levelLabel[s.level]}</small>{/if}</div>
 {/each}</div></section></div>
 {:else}
 <MachineCard {card} {now} detail/>
 {#if card.issues.length||machine==='thinkpad-e480'&&data.auditIssue}
 <section class="banner"><h2>Cần chú ý</h2><ul>{#each [...card.issues,...(machine==='thinkpad-e480'&&data.auditIssue?[data.auditIssue]:[])] as i}<li>{i.text}</li>{/each}</ul></section>{/if}
 <section><div class="section-head"><h2>Lịch sử</h2><div class="segments" aria-label="Khoảng thời gian" role="group">
 {#each [24,168] as n}<button aria-pressed={span===n} onclick={()=>span=n===24?24:168}>{n===24?'24 giờ':'7 ngày'}</button>{/each}</div></div>
 {#if d.history===null}<p class="panel placeholder">Chưa rõ · Không đọc được lịch sử của máy.</p>
 {:else}<div class="charts">{#each metrics.filter(m=>m!=='Temperature'||machine!=='vps'||card.temperature!==null) as metric}<MetricChart id={card.id} {metric} rows={d.history} {span} {now}/>{/each}</div>{/if}</section>
 <details class="panel technical"><summary>Chi tiết kỹ thuật</summary>
 <dl><dt>Thời gian hoạt động</dt><dd>{selected?.uptime_s!=null?num(selected.uptime_s/3600)+' giờ':unknown}</dd>
 <dt>Load · 1 / 5 / 15 phút</dt><dd>{selected?.load_x100?.map(n=>num(n/100)).join(' / ')??unknown}</dd><dt>Swap · đã dùng / tổng</dt><dd>{selected?.swap_bytes?.map(gb).join(' / ')??unknown}</dd>
 {#if selected?.psi_bp?.memory}<dt>RAM PSI · some avg60</dt><dd>{num(selected.psi_bp.memory[1]/100)}%</dd>{#if selected.psi_bp.memory.length===6}<dt>RAM PSI · full avg10 / 60 / 300</dt><dd>{selected.psi_bp.memory.slice(3).map(x=>num(x/100)+'%').join(' / ')}</dd>{/if}{/if}
 <dt>Mạng · nhận / gửi</dt><dd>{selected?.network_bps?selected.network_bps.map(num).join(' / ')+' B/s':unknown}</dd></dl></details>
 {#if machine==='thinkpad-e480'}<section><div class="section-head"><h2>Nhật ký cập nhật</h2></div><div class="panel log">{#if d.events===null}<p>{unknown}</p>{:else}
 {#each data.events as e}<div><b>{auditLabel(e)}</b><small>{when(e.observed)}</small></div>{:else}<p>Không có thay đổi phiên bản, lỗi hoặc phục hồi.</p>{/each}{/if}</div></section>{/if}
 {/if}{/if}
 {#if demo}<footer>Bản minh họa · Dữ liệu giả</footer>{/if}
</main>