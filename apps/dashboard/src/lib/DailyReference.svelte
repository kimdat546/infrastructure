<script lang="ts">
  import {onMount} from 'svelte';
  import type {Compared} from './private-api';
  let {data}:{data:Compared}=$props();
  const ref=$derived(data.reference);
  const count=$derived(data.traffic.account.requests);
  const pct=$derived(Math.floor(count*10000/ref.daily_requests)/100);
  const stamp=(epoch:number)=>new Date(epoch*1000).toISOString().slice(0,16).replace('T',' ');
  let now=$state(Date.now()/1000);
  const closed=$derived(ref.window_closed || now>=ref.reset_unix);
  const warning=$derived(!closed && ref.threshold_pct!==null);
  onMount(()=>{
    const timer=setInterval(()=>now=Date.now()/1000,15000);
    return ()=>clearInterval(timer);
  });
</script>
<section class="daily" class:warning aria-label="Daily request reference">
  <div class="line">
    <h2>Workers Free · Daily reference</h2>
    <strong>{pct.toLocaleString('en-US',{maximumFractionDigits:2})}%</strong>
  </div>
  <div class="line">
    <span>{count.toLocaleString('en-US')} estimated requests / {ref.daily_requests.toLocaleString('en-US')}</span>
    <span class:warn={warning}>{closed?'Past UTC day':warning?ref.threshold_pct+'% threshold reached':'Below 70% at collection'}</span>
  </div>
  <div class="track" aria-hidden="true">
    <div style:width={Math.min(100,pct)+'%'}></div>
    <i></i><i></i>
  </div>
  <p class="muted">Through {stamp(data.traffic.end)} UTC · {closed?'Window ended':'Reset'} {stamp(ref.reset_unix)} UTC</p>
  <p class="muted">Owner-reported plan · Thresholds 70%, 90%, 100% · Remaining quota unverified</p>
</section>
<style>
  .daily{padding:14px 16px;background:var(--surface);border:1px solid var(--border);border-radius:8px}
  .line{display:flex;align-items:baseline;justify-content:space-between;flex-wrap:wrap;gap:4px 12px}
  strong{font-variant-numeric:tabular-nums;font-size:20px}
  .track{position:relative;background:var(--canvas);height:10px;margin:10px 0;border-radius:3px;overflow:hidden}
  .track div{height:100%;background:var(--focus)}i+i{left:90%}i{left:70%;position:absolute;top:0;bottom:0;border-left:2px solid var(--muted)}
  .warning{border-left:5px solid var(--primary)}.warning .track div{background:var(--primary)}
  p{font-size:13px}
</style>
