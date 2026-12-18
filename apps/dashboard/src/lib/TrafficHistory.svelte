<script lang="ts">
  import type {Day} from './private-api';
  let {days}:{days:Day[]}=$props();
  let period=$state(30);
  let metric=$state(1);
  let selected=$state<number|null>(null);
  const labels=['Requests','Errors','Subrequests'];
  const number=(n:number)=>n.toLocaleString('en-US');
  const date=(t:number)=>new Date(t*1000).toLocaleDateString('en-GB',{timeZone:'UTC',day:'numeric',month:'short'});
  const sum=(rows:Day[])=>rows.reduce((n,d)=>n+d[metric],0);
  const rows=$derived(days.slice(-period));
  const total=$derived(sum(rows));
  const prior=$derived(sum(days.slice(-14,-7)));
  const peak=$derived(Math.max(1,...rows.map(d=>d[metric])));
  const active=$derived(rows.find(d=>d[0]===selected)??rows[rows.length-1]);
</script>
<section class="trend" aria-label="Workers history">
  <header>
    <div><h2>Workers traffic</h2><p class="muted">Account estimates · Complete UTC days</p></div>
    <div class="tools">
      <select aria-label="Traffic metric" bind:value={metric}>
        {#each labels as label,i}<option value={i+1}>{label}</option>{/each}
      </select>
      {#each [7,30] as n}
        <button class:primary={period===n} aria-pressed={period===n} onclick={()=>{period=n;selected=null;}}>{n}d</button>
      {/each}
    </div>
  </header>
  <div class="summary">
    <div><strong>{number(total)}</strong> {labels[metric-1].toLowerCase()}
      {#if period===7}
        <p class="muted">{#if prior>0}{total>prior?'+':''}{((total/prior-1)*100).toFixed(1)}% vs previous 7 days{:else}Previous 7 days · 0{/if}</p>
      {/if}
    </div>
    <output>{date(active[0])} · {number(active[metric])}</output>
  </div>
  <div class="plot" role="group" aria-label="Daily totals">
    {#each rows as row (row[0])}
      <button class="bar" class:chosen={active===row} aria-label={date(row[0])+', '+number(row[metric])+' '+labels[metric-1]}
        onmouseenter={()=>selected=row[0]} onfocus={()=>selected=row[0]} onclick={()=>selected=row[0]}>
        <span style:height={100*row[metric]/peak+'%'}></span>
      </button>
    {/each}
  </div>
  <div class="dates muted"><span>{date(rows[0][0])}</span><span>{date(rows[rows.length-1][0])}</span></div>
  <details>
    <summary>Daily breakdown · {period} days</summary>
    <div class="table-scroll"><table aria-label="Daily Workers totals">
      <thead><tr><th scope="col">Date (UTC)</th>{#each labels as l}<th scope="col">{l}</th>{/each}</tr></thead>
      <tbody>{#each rows.slice().reverse() as row}
        <tr><th scope="row">{new Date(row[0]*1000).toISOString().slice(0,10)}</th>
          {#each row.slice(1) as n}<td class="mono">{number(n)}</td>{/each}
        </tr>
      {/each}</tbody>
    </table></div>
  </details>
</section>
<style>
  .trend{background:var(--surface);border:1px solid var(--border);border-radius:8px;padding:16px;font-variant-numeric:tabular-nums}
  header,.summary,.dates,.tools{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  h2{margin:0}.tools button{padding:6px 9px}.summary{margin:16px 0 10px}.summary strong{font-size:25px}
  output{background:var(--canvas);padding:4px 8px;border-radius:4px;font-weight:600}
  .plot{height:128px;display:flex;gap:clamp(2px,.45vw,7px);border-bottom:1px solid var(--edge);
    background:repeating-linear-gradient(0deg,transparent 0 31px,color-mix(in srgb,var(--border) 24%,transparent) 31px 32px)}
  .bar{display:flex;flex:1;align-items:end;justify-content:center;height:100%;min-width:0;box-shadow:none;border:0;background:transparent;padding:0;border-radius:0}
  .bar span{background:var(--primary);border-radius:3px 3px 0 0;width:100%;max-width:72px}
  .bar.chosen span{background:var(--focus)}.bar.chosen{box-shadow:0 2px var(--focus)}
  .dates{margin-top:6px;font-size:12px}details{border:0;padding:0;margin:14px 0 0}summary{font-size:13px}.table-scroll{margin-top:12px}
  @media(max-width:520px){.trend{padding:10px}.tools{margin-top:4px}.summary{font-size:13px}.summary strong{font-size:21px}}
</style>
