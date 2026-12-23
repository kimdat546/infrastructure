<script lang="ts">
  import {onMount} from 'svelte';
  import {audit, reasons, type Audit} from './audit';
  import {extra} from './operations';
  let rows=$state<Audit[]>([]);
  let status=$state('Loading events…');
  let problems=$state(false);
  let visible=$derived(rows.filter(a=>!problems||!['installed','accepted'].includes(a.code)));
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
    <label><input type="checkbox" bind:checked={problems}/> Only errors and recoveries</label>
    {#each visible as row (row.node+row.trace)}
      <details>
        <summary>{new Date(row.observed*1000).toISOString().slice(0,19).replace('T',' ')} UTC · {row.node} · {row.action} · {row.code}</summary>
        <p>{reasons[row.code]}</p>
        <p>Actor · {row.action==='sample'?'Agent':'Updater'} on {row.node} · Build {row.version} → {row.target} · {row.elapsed_ms} ms</p>
        <p class="mono">Trace · {row.trace}</p>
      </details>
    {:else}<p>No issues in the latest reports.</p>{/each}
  {:else}<p class="muted">{status}</p>{/if}
</section>
