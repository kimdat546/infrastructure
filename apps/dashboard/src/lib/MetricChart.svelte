<script lang="ts">
 import type {Host} from './machine';
 import {hours, type Hour,type Metric} from './machine-history';
 import {num,when,unknown,heat} from './presentation';
 let {metric,id,rows,span,now}:{metric:Metric,id:Host,rows:Hour[],span:24|168,now:number}=$props();
 const thermal=$derived(id==='mac'&&metric==='Temperature');
 const series=$derived.by(()=>{const a=hours(rows,id,metric,span,now);if(!thermal)return a;
 const m=new Map(rows.filter(r=>r.node===id).map(r=>[r.hour,r.thermal_max]));return a.map(p=>({...p,value:m.get(p.hour)??null}));});
 let picked=$state<number|null>(null);const last=$derived(series.findLastIndex(p=>p.value!==null));
 const idx=$derived(picked===null?last:Math.min(picked,span-1)),item=$derived(series[idx]);
 const vals=$derived(series.flatMap(p=>p.value===null?[]:[p.value]));
 const lo=$derived(thermal?0:Math.min(0,...vals)),hi=$derived(thermal?3:Math.max(100,...vals));
 const axisTicks=$derived(thermal?[3,2,1,0]:[hi,(hi+lo)/2,lo]);
 const label=$derived(metric==='Temperature'?'Nhiệt độ':metric==='Disk'?'Disk':metric);
 const display=(v:number|null|undefined)=>v==null?unknown:thermal?Object.values(heat)[v]:num(v)+(metric==='Temperature'?' °C':'%');
 const x=(i:number)=>2+i*96/(span-1)+'%', y=(v:number)=>90-80*(v-lo)/(hi-lo)+'%';
 const clock=(t:number)=>new Intl.DateTimeFormat('vi-VN',{timeZone:'Asia/Ho_Chi_Minh',...(span===168?{day:'2-digit',month:'2-digit'}:{}),hour:'2-digit',hourCycle:'h23'}).format(t*1000);
 function point(e:PointerEvent){const box=(e.currentTarget as HTMLElement).getBoundingClientRect();picked=Math.max(0,Math.min(span-1,Math.round(((e.clientX-box.left)/box.width-.02)/.96*(span-1))));}
</script>
<div class="chart panel" data-series={id+':'+metric}>
 <div class="split"><h3>{label}</h3><strong>{display(item?.value)}</strong></div>
 {#if vals.length}
  <div class="plot"><div class="axis" class:thermal-axis={thermal}>{#each axisTicks as tick}<span>{display(tick)}</span>{/each}</div>
  <div class="interactive-plot" role="slider" aria-label={'Giờ quan sát '+label} aria-valuenow={idx} aria-valuemin="0" aria-valuemax={span-1} aria-valuetext={when(item.hour)+': '+display(item.value)} tabindex="0" onpointermove={point} onpointerdown={point}
   onkeydown={e=>{if(['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();picked=e.key==='Home'?0:e.key==='End'?span-1:Math.min(span-1,Math.max(0,idx+(e.key==='ArrowLeft'?-1:1)))}}}>
   <svg width="100%" height="140" aria-hidden="true">
   {#each axisTicks as tick}<line class="gridline" x1="0" x2="100%" y1={y(tick)} y2={y(tick)}/>{/each}
   {#each series as p,i}{#if p.value!==null}
    {@const prev=series[i-1]?.value}
    {#if prev!=null}<line class="curve" x1={x(i-1)} y1={y(prev)} x2={x(i)} y2={y(p.value)} vector-effect="non-scaling-stroke"/>{/if}
    {#if prev==null&&series[i+1]?.value==null}<circle cx={x(i)} cy={y(p.value)} r="2.4"/>{/if}
   {/if}{/each}
   <line class="cursor" x1={x(idx)} x2={x(idx)} y1="0" y2="100%"/>{#if item.value!=null}<circle cx={x(idx)} cy={y(item.value)} r="4"/>{/if}
   </svg>
  </div></div>
  <div class="ticks"><span>{clock(series[0].hour)}</span><span>{clock(series[Math.floor(span/2)].hour)}</span><span>{clock(series[span-1].hour)} ICT</span></div>
  <small>{when(item.hour)} · {display(item.value)}</small>
 {:else}<p class="muted">Chưa có mẫu trong khoảng này.</p>{/if}
</div>
<style>
 .thermal-axis{white-space:nowrap;padding-block:7px}
</style>
