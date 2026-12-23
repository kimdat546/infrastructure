<script lang="ts">
  import {onMount} from 'svelte';
  import {hosts,reading,type Reading,type Sample} from './machine';
  import {devices,extra} from './operations';
  import MachineTrends from './MachineTrends.svelte';
  import {machineSignals} from './dashboard-health';
  import MachineAttention from './MachineAttention.svelte';
  import {age,ict} from './dashboard-time';
  import type {Snapshot} from './private-api';
  let {overview=null}:{overview?:Snapshot|null}=$props();
  const names={vps:'VPS','thinkpad-e480':'ThinkPad E480',mac:'Mac',lab:'Local test'};
  let remote=$state<Sample[]>([]);
  let message=$state('Checking telemetry…');
  let now=$state(Math.floor(Date.now()/1000));
  const fmt=(n:number)=>n.toLocaleString('en-US',{maximumFractionDigits:1});
  const bytes=(n:number)=>n<1024?n+' B':n<1048576?fmt(n/1024)+' KiB':n<1073741824?fmt(n/1048576)+' MiB':fmt(n/1073741824)+' GiB';
  const metrics=(s:Sample)=>{
    const capacity=(name:string,p:[number,number]|null)=>({name,pct:p?100*(1-p[1]/p[0]):null,
      value:p?bytes(p[1])+' available of '+bytes(p[0]):'Unknown'});
    return [
      {name:'CPU',pct:s.cpu_bp===null?null:s.cpu_bp/100,value:'Sampled utilization'},
      capacity('Memory',s.memory_bytes),capacity('Root disk',s.root_bytes)
    ];
  };
  // Schema 2 overload signals; schema 1 samples show Unknown. Pressure uses the 60-second window.
  const pct=(bp:number)=>fmt(bp/100)+'%';
  const overload=(r:Reading,h:ReturnType<typeof machineSignals>)=>{
    const p=r.psi_bp;
    const psi=p&&[p.cpu&&'CPU '+pct(p.cpu[1]),p.memory&&'memory '+pct(p.memory[1]),p.io&&'IO '+pct(p.io[1])].filter(Boolean).join(' · ');
    const heat=r.thermal??(r.temp_dc===null?null:fmt(r.temp_dc/10)+' °C');
    return [
      {name:'Load',value:r.load_x100?r.load_x100.map(n=>(n/100).toFixed(2)).join(' / '):'Unknown',warn:false},
      {name:'Swap',value:r.swap_bytes?bytes(r.swap_bytes[0])+' of '+bytes(r.swap_bytes[1]):'Unknown',warn:false},
      {name:'Pressure',value:r.mem_pressure?'Memory '+r.mem_pressure:[psi, h.fullStall?'full memory stall observed':null].filter(Boolean).join(' · ')||'Unknown',
        warn:!!h.pressure},
      {name:'Thermal',value:(heat??h.note??'Unknown')+(h.limited?' · CPU limited to '+r.cpu_limit_pct+'%':''),
        warn:!!h.thermal||h.limited}
    ];
  };
  onMount(()=>{
    const c=new AbortController();
    const timer=setTimeout(()=>c.abort(),5000);
    const tick=setInterval(()=>now=Math.floor(Date.now()/1000),15000);
    extra('machines',c.signal).then(data=>{
      const samples=devices(data,Math.floor(Date.now()/1000));
      remote=samples??[];
      message=samples===null?'Remote feed disconnected':'Remote feed · '+samples.length+' of 3 reporting';
    }).catch(()=>message='Remote feed unavailable').finally(()=>clearTimeout(timer));
    return ()=>{c.abort();clearTimeout(timer);clearInterval(tick);};
  });
</script>
{#if overview}
<MachineAttention {remote} {now} snapshot={overview} {message}/>
{:else}
<section aria-label="Machine telemetry">
  <h2>Machine telemetry</h2>
  <p class="muted">{message}</p>
  <div class="grid">
    {#each hosts as id}
      {@const sample=remote.find(x=>x.node===id)}
      <article>
        <header><strong>{names[id]}</strong><small>{id==='mac'?'macOS':'Debian'}</small></header>
        {#if sample && sample.observed<=now}
          {@const h=machineSignals(reading(sample),now)}
          <p class="status" class:warn={h.stale}>
            Signed sample{h.stale?' · Stale':''}
          </p>
          <small>{ict(sample.observed)} · {age(sample.observed,now)}</small>
          {#each metrics(sample) as metric}
            <div class="metric" class:warn={(metric.name==='Memory'&&h.ram)||(metric.name==='Root disk'&&h.disk)}>
              <header><span>{metric.name}</span><strong>{metric.pct===null?'Unknown':fmt(metric.pct)+'%'}</strong></header>
              {#if metric.pct!==null}
                <meter aria-label={metric.name} value={metric.pct} min="0" max="100"></meter>
                <small>{metric.value}</small>
              {/if}
            </div>
          {/each}
          <p>Uptime · {sample.uptime_s===null?'Unknown':Math.floor(sample.uptime_s/86400)+'d '+Math.floor(sample.uptime_s%86400/3600)+'h '+Math.floor(sample.uptime_s%3600/60)+'m'}</p>
          <p>Network · {sample.network_bps?bytes(sample.network_bps[0])+'/s in · '+bytes(sample.network_bps[1])+'/s out':'Unknown'}</p>
          {#each overload(reading(sample),h) as signal}
            <p class:warn={signal.warn}>{signal.name} · {signal.value}</p>
          {/each}
          {#if h.missing.length}<small>Unknown: {h.missing.join(', ')}</small>{/if}
        {:else}
          <p class="muted">{sample?'Sample ahead of clock':'No sample received'}</p>
        {/if}
      </article>
    {/each}
  </div>
  <p class="muted">Samples older than 15 minutes are marked stale. Memory and disk show the share unavailable. Network includes non-loopback interfaces on Linux and Ethernet or Wi-Fi interfaces on Mac.</p>
</section>
<MachineTrends/>
{/if}
<style>
  .grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(255px,100%),1fr));gap:12px;margin:16px 0}
  article{padding:16px;border:1px solid var(--border);border-radius:7px;background:var(--surface);font-variant-numeric:tabular-nums}
  header{display:flex;justify-content:space-between;align-items:baseline;gap:6px}
  article>header{font-size:17px;border-bottom:1px solid var(--border);padding-bottom:8px;margin-bottom:10px}
  small{color:var(--muted);font-size:12px}
  meter{width:100%;display:block;height:14px}
  .metric{margin:14px 0}
  article p{font-size:13px}
</style>
