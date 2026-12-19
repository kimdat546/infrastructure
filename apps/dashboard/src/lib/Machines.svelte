<script lang="ts">
  import {onMount} from 'svelte';
  import {hosts,parseSample,reading,type Reading,type Sample} from './machine';
  import {devices,extra} from './operations';
  const names={vps:'VPS','thinkpad-e480':'ThinkPad E480',mac:'Mac',lab:'Local test'};
  let remote=$state<Sample[]>([]);
  let local=$state<Sample[]>([]);
  let message=$state('Checking telemetry…');
  let error=$state(false);
  let now=$state(Math.floor(Date.now()/1000));
  let busy=$state(false);
  const fmt=(n:number)=>n.toLocaleString('en-US',{maximumFractionDigits:1});
  const stamp=(n:number)=>new Date(n*1000).toISOString().slice(0,19).replace('T',' ')+' UTC';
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
  const overload=(r:Reading)=>{
    const p=r.psi_bp;
    const psi=p&&[p.cpu&&'CPU '+pct(p.cpu[1]),p.memory&&'memory '+pct(p.memory[1]),p.io&&'IO '+pct(p.io[1])].filter(Boolean).join(' · ');
    const heat=r.thermal??(r.temp_dc===null?null:fmt(r.temp_dc/10)+' °C');
    return [
      {name:'Load',value:r.load_x100?r.load_x100.map(n=>(n/100).toFixed(2)).join(' / '):'Unknown',warn:false},
      {name:'Swap',value:r.swap_bytes?bytes(r.swap_bytes[0])+' of '+bytes(r.swap_bytes[1]):'Unknown',warn:false},
      {name:'Pressure',value:r.mem_pressure?'Memory '+r.mem_pressure:psi||'Unknown',
        warn:r.mem_pressure==='warn'||r.mem_pressure==='critical'||(p?.memory?.[1]??0)>=1000},
      {name:'Thermal',value:(heat??'Unknown')+(r.cpu_limit_pct!==null&&r.cpu_limit_pct<100?' · CPU limited to '+r.cpu_limit_pct+'%':''),
        warn:r.thermal==='serious'||r.thermal==='critical'||(r.cpu_limit_pct??100)<100}
    ];
  };
  async function openFile(event:Event){
    const input=event.currentTarget as HTMLInputElement;
    const f=input.files?.[0];input.value='';
    if(!f||busy)return;
    error=false;busy=true;
    try{
      if(f.size>1024)throw Error();
      const s=parseSample(await f.text(),Math.floor(Date.now()/1000),true);
      local=[...local.filter(x=>x.node!==s.node),s];
    }catch{error=true;}
    finally{busy=false;}
  }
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
<section aria-label="Machine telemetry">
  <h2>Machine telemetry</h2>
  <p class="muted">{message}</p>
  <div class="grid">
    {#each [...hosts,...(local.some(x=>x.node==='lab')?['lab' as const]:[])] as id}
      {@const file=local.find(x=>x.node===id)}
      {@const sample=file??remote.find(x=>x.node===id)}
      <article>
        <header><strong>{names[id]}</strong><small>{id==='mac'?'macOS':id==='lab'?'Preview':'Debian'}</small></header>
        {#if sample}
          <p class="status" class:warn={now-sample.observed>=900}>
            {file?'Local file · Unverified':'Signed sample'}{now-sample.observed>=900?' · Stale':''}
          </p>
          <small>{stamp(sample.observed)}</small>
          {#each metrics(sample) as metric}
            <div class="metric">
              <header><span>{metric.name}</span><strong>{metric.pct===null?'Unknown':fmt(metric.pct)+'%'}</strong></header>
              {#if metric.pct!==null}
                <meter aria-label={metric.name} value={metric.pct} min="0" max="100"></meter>
                <small>{metric.value}</small>
              {/if}
            </div>
          {/each}
          <p>Uptime · {sample.uptime_s===null?'Unknown':Math.floor(sample.uptime_s/86400)+'d '+Math.floor(sample.uptime_s%86400/3600)+'h '+Math.floor(sample.uptime_s%3600/60)+'m'}</p>
          <p>Network · {sample.network_bps?bytes(sample.network_bps[0])+'/s in · '+bytes(sample.network_bps[1])+'/s out':'Unknown'}</p>
          {#each overload(reading(sample)) as signal}
            <p class:warn={signal.warn}>{signal.name} · {signal.value}</p>
          {/each}
          {#if file}<button onclick={()=>local=local.filter(x=>x.node!==id)}>Remove preview</button>{/if}
        {:else}
          <p class="muted">No sample received</p>
        {/if}
      </article>
    {/each}
  </div>
  <div class="empty">
    <h2>Preview a sample</h2>
    <p>Choose the JSON output of <code>infra-agent sample</code>. The file stays in this tab and clears on refresh or navigation.</p>
    <label>Local JSON <input type="file" accept=".json,application/json" onchange={openFile} disabled={busy}/></label>
    {#if error}<p role="alert">Invalid or oversized sample. Previous readings are unchanged.</p>{/if}
  </div>
  <p class="muted">Samples older than 15 minutes are marked stale. Memory and disk show the share unavailable. Network includes non-loopback interfaces on Linux and Ethernet or Wi-Fi interfaces on Mac.</p>
</section>
<style>
  .grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(255px,100%),1fr));gap:12px;margin:16px 0}
  article{padding:16px;border:1px solid var(--border);border-radius:7px;background:var(--surface);font-variant-numeric:tabular-nums}
  header{display:flex;justify-content:space-between;align-items:baseline;gap:6px}
  article>header{font-size:17px;border-bottom:1px solid var(--border);padding-bottom:8px;margin-bottom:10px}
  small{color:var(--muted);font-size:12px}
  meter{width:100%;display:block;height:14px}
  .metric{margin:14px 0}
  label{display:block;margin:12px 0 4px}button{margin-top:10px}
  article p{font-size:13px}
</style>
