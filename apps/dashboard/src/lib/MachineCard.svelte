<script lang="ts">
 import {num,gb,when,ago,unknown,levelLabel,type Card} from './presentation';
 let {card,now,detail=false}:{card:Card,now:number,detail?:boolean}=$props();
 let open=$state(false);
 const showTemperature=$derived(detail&&(card.id!=='vps'||card.temperature!==null));
</script>
<article class="machine panel" class:detail>
 <div class="machine-title">
   <div><p class="kicker">{card.id==='mac'?'macOS':'Linux'}</p>
   {#if detail}<h1>{card.name}</h1>{:else}<h3><a class="stretch" href={'/machines/'+card.id+'/'}>{card.name}</a></h3>{/if}</div>
   <div class="status-wrap">
   <button type="button" class="signal" aria-label={'Lần cập nhật cuối của '+card.name+' · '+(card.online===true?'online':card.online===false?'Mất tín hiệu':unknown)} aria-expanded={open} onfocus={()=>open=true} onblur={()=>open=false} onpointerenter={()=>open=true} onpointerleave={()=>open=false} onclick={()=>open=true} onkeydown={e=>{if(e.key==='Escape')open=false}}>
    <span class="dot" class:green={card.online===true} class:red={card.online===false}></span>{card.online===true?'online':card.online===false?'Mất tín hiệu':unknown}</button>
   {#if open}<div class="tip" role="status">{card.r?when(card.r.observed)+' · '+ago(card.r.observed,now):unknown}</div>{/if}
   </div>
 </div>
 {#if detail}<p class="muted">Lần cập nhật cuối: {card.r?when(card.r.observed)+' · '+ago(card.r.observed,now):unknown}</p>{/if}
 <div class="meters" class:four-metrics={showTemperature}>
 {#each card.metrics as m}
 <div class="metric" data-level={m.level}>
  <div class="split"><span>{m.name}</span><b>{m.value==null?unknown:num(m.value)+'%'}{#if m.level==='warn'||m.level==='danger'}<small><span class="severity-long">{' · '+levelLabel[m.level]}</span><span class="severity-short" aria-hidden="true">{m.level==='danger'?'▲':'△'}</span></small>{/if}</b></div>
  {#if m.value!=null}<progress aria-label={m.name} max="100" value={m.value}></progress>{:else}<span class="no-meter"></span>{/if}
  {#if detail&&m.free!=null}<small>Còn {gb(m.free)}</small>{/if}
 </div>
 {/each}
 {#if showTemperature}
 <div class="metric temperature" data-level={card.thermalLevel}>
  <div class="split"><span>Nhiệt độ</span><b>{card.temperature??unknown}{#if card.id!=='mac'&&(card.thermalLevel==='warn'||card.thermalLevel==='danger')}<small>{' · '+levelLabel[card.thermalLevel]}</small>{/if}</b></div>
 </div>
 {/if}
 </div>
</article>

<style>
 .detail .meters.four-metrics{grid-template-columns:repeat(4,minmax(0,1fr))}
 .detail .metric{min-width:0}
 .detail .metric .split{display:grid;gap:4px}
 .temperature{overflow-wrap:anywhere}
 @media(max-width:720px){
   .detail .meters.four-metrics{grid-template-columns:repeat(2,minmax(0,1fr))}
 }
</style>
