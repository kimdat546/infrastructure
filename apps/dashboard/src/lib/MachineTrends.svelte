<script lang="ts">
  import {onMount} from 'svelte';
  import {extra} from './operations';
  import {history,hours,metrics,type Hour} from './machine-history';
  import {ict} from './dashboard-time';
  import {names,roster} from './dashboard-health';
  let rows=$state<Hour[]>([]),status=$state<'loading'|'ready'|'error'|'disconnected'>('loading');
  let span=$state<24|168>(24),now=$state(0);
  const value=(n:number)=>n.toLocaleString('en-US',{maximumFractionDigits:1});
  onMount(()=>{
    const c=new AbortController(),timer=setTimeout(()=>c.abort(),8000);
    extra('machine-history',c.signal).then(v=>{
      now=Math.floor(Date.now()/1000);const r=history(v,now);
      rows=r??[];status=r===null?'disconnected':'ready';
    }).catch(()=>status='error').finally(()=>clearTimeout(timer));
    return ()=>{clearTimeout(timer);c.abort();};
  });
</script>
<section aria-label="Machine history">
  <header><div><p class="eyebrow">TRENDS</p><h2>Machine history</h2></div>
  <div class="ranges" role="group" aria-label="History window">
    {#each [24,168] as n}<button aria-pressed={span===n} class:primary={span===n} onclick={()=>span=n===24?24:168}>{n===24?'24h':'7d'}</button>{/each}
  </div></header>
  {#if status==='loading'}<p role="status">Loading hourly machine history…</p>
  {:else if status==='error'}<p role="status">Machine history unavailable. Current readings are separate.</p>
  {:else if status==='disconnected'}<p>Machine history is not connected.</p>
  {:else if rows.length===0}<p>No hourly samples received for any machine.</p>
  {:else}
    <p class="muted">Hourly CPU and capacity averages; temperature is the hourly maximum. The current hour is partial. Gaps mean no reading, not zero.</p>
    <p class="muted">{ict(now-now%3600-(span-1)*3600)} → {ict(now)}</p>
    {#each roster as id}
      {@const series=metrics.map(m=>hours(rows,id,m,span,now))}
      <article>
        <h3>{names[id]}</h3>
        {#each metrics as metric,index}
          {@const points=series[index]}
          {@const available=points.filter(p=>p.value!==null)}
          {@const latest=available.at(-1)}
          {@const unit=metric==='Temperature'?' °C':'%'}
          <div class="series" data-series={id+':'+metric} data-observed={available.length}>
            <div><strong>{metric} <span class="last">{latest?'Latest: '+value(latest.value!)+unit:'No reading'}</span></strong><small>{available.length}/{span} h</small></div>
            {#if available.length}
              {@const lo=metric==='Temperature'?Math.min(0,...available.map(p=>p.value!)):0}
              {@const hi=metric==='Temperature'?Math.max(1,...available.map(p=>p.value!)):100}
              {@const x=(i:number)=>(i+.5)*100/span+'%'}
              {@const y=(v:number)=>(92-84*(v-lo)/(hi-lo))+'%'}
              <svg width="100%" height="45" role="img" aria-label={metric+': '+available.length+' observed hours. Full readings in the table.'}>
                {#each points as p,i}
                  {#if p.value!==null}
                    {@const previous=points[i-1]?.value}
                    {@const next=points[i+1]?.value}
                    {#if previous!=null}
                      <line data-from={i-1} data-to={i} x1={x(i-1)} x2={x(i)} y1={y(previous)} y2={y(p.value)} vector-effect="non-scaling-stroke"/>
                    {/if}
                    {#if previous==null && next==null}
                      <circle data-slot={i} cx={x(i)} cy={y(p.value)} r="2"><title>{ict(p.hour)}: {value(p.value)}{unit}</title></circle>
                    {/if}
                  {/if}
                {/each}
              </svg>
              {#if latest}<small>Latest reading: {ict(latest.hour)}</small>{/if}
              <small>{value(lo)}–{value(hi)}{metric==='Temperature'?' °C':'%'}</small>
            {:else}<small>No readings in this window.</small>{/if}
          </div>
        {/each}
        <details><summary>Hourly readings · {names[id]}</summary>
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (Focusable horizontal table on narrow screens.) -->
          <div class="table-scroll" role="region" aria-label={'Scrollable hourly readings · '+names[id]} tabindex="0"><table><caption class="sr-only">Hourly readings for {names[id]}</caption>
            <thead><tr><th>Hour (ICT)</th><th>CPU %</th><th>RAM %</th><th>Disk %</th><th>Max °C</th></tr></thead>
            <tbody>{#each series[0].slice().reverse() as p,i}<tr><th>{ict(p.hour)}</th>{#each series as s}<td>{s[span-1-i].value===null?'—':value(s[span-1-i].value!)}</td>{/each}</tr>{/each}</tbody>
          </table></div>
        </details>
      </article>
    {/each}
  {/if}
</section>
<style>
  header,.ranges,.series>div{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  section,article{min-width:0}article{background:var(--surface);border:1px solid var(--border);border-radius:8px;padding:14px;margin:12px 0}
  h2,h3,.eyebrow{margin:0}small{color:var(--muted)}.series{margin:12px 0;display:grid;gap:3px}
  svg{display:block;height:45px;width:100%;background:var(--canvas);border-bottom:1px solid var(--edge)}line{stroke:var(--text);stroke-width:1.75;stroke-linecap:round}circle{fill:var(--text)}.last{font-size:.82em;font-weight:500;margin-inline-start:.4em}
  details{padding:8px}summary:focus-visible{outline:2px solid var(--focus)}
</style>
