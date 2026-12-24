<script lang="ts">
 import {num,gb,when,ago,unknown,levelLabel,type Card} from './presentation';
 let {card,now,detail=false}:{card:Card,now:number,detail?:boolean}=$props();
 let open=$state(false);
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
 <div class="meters">
 {#each card.metrics as m}
 <div class="metric" data-level={m.level}>
  <div class="split"><span>{m.name}</span><b>{m.value==null?unknown:num(m.value)+'%'}{#if m.level==='warn'||m.level==='danger'} <small>· {levelLabel[m.level]}</small>{/if}</b></div>
  {#if m.value!=null}<progress aria-label={m.name} max="100" value={m.value}></progress>{:else}<span class="no-meter"></span>{/if}
  {#if detail&&m.free!=null}<small>Còn {gb(m.free)}</small>{/if}
 </div>
 {/each}
 </div>
</article>