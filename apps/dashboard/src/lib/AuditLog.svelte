<script lang="ts">
  import {onMount} from 'svelte';
  import {audit, reasons, type Audit} from './audit';
  import {extra} from './operations';
  import {ict,age} from './dashboard-time';
  let rows=$state<Audit[]>([]);
  let status=$state('Loading events…');
  const groups=$derived([rows.filter(a=>a.code!=='accepted'&&a.code!=='installed'),
    rows.filter(a=>a.code==='installed'),rows.filter(a=>a.code==='accepted')]);
  onMount(()=>{
    const c=new AbortController();
    const timer=setTimeout(()=>c.abort(),5000);
    extra('audit',c.signal).then(data=>{
      if(data===null){status='Agent reporting is not connected.';return;}
      if(!Array.isArray(data)||data.length>20)throw Error();
      rows=data.map(x=>audit(x,Math.floor(Date.now()/1000)));
      status='No events received yet.';
    }).catch(()=>status='Audit log unavailable.').finally(()=>clearTimeout(timer));
    return ()=>{clearTimeout(timer);c.abort();};
  });
</script>
<section aria-label="Agent audit log">
  <h2>Agent audit log</h2>
  <p class="muted">ThinkPad (thinkpad-e480) sends updater events here. Mac and VPS send machine samples, not audit events. See Machines for their latest samples.</p>
  {#if rows.length}
    <p class="muted">Last 20 reports in order of receipt. Times below are from the device.</p>
    {#snippet entry(row:Audit)}
      <details><summary>{ict(row.observed)} · {age(row.observed,Date.now()/1000)} · {row.node} · {row.code}</summary>
        <p>{reasons[row.code]}</p><p>Actor · {row.action==='sample'?'Agent':'Updater'} · Build {row.version} → {row.target} · {row.elapsed_ms} ms</p>
        <p class="mono">Trace · {row.trace}</p>
      </details>
    {/snippet}
    <h3>Issues and recoveries</h3>
    {#each groups[0] as row}{@render entry(row)}{:else}<p>No issues or recoveries in these reports.</p>{/each}
    {#if groups[1].length}<h3>Installations</h3>{#each groups[1] as row}{@render entry(row)}{/each}{/if}
    {#if groups[2].length}<details><summary>Accepted samples ({groups[2].length})</summary>
      {#each groups[2] as row}{@render entry(row)}{/each}
    </details>{/if}
  {:else}<p class="muted">{status}</p>{/if}
</section>
