<script lang="ts">
  import {onMount} from 'svelte';
  import MetricTable from './MetricTable.svelte';
  import {loadSnapshot,type Snapshot} from './private-api';
  let {title}:{title:string}=$props();
  let status=$state<'loading'|'ready'|'denied'|'error'>('loading');
  let snapshot=$state<Snapshot|null>(null);
  let request:AbortController|undefined;
  async function refresh(){
    request?.abort();const controller=new AbortController();request=controller;
    status='loading';snapshot=null;
    const timer=setTimeout(()=>controller.abort(),5000);
    try{const result=await loadSnapshot(controller.signal);if(request!==controller)return;snapshot=result;status='ready';}
    catch(e){if(request!==controller)return;status=e instanceof Error&&e.message==='Access denied'?'denied':'error';}
    finally{clearTimeout(timer);}
  }
  onMount(()=>{void refresh();return()=>{const previous=request;request=undefined;previous?.abort();};});
  let section=$derived(snapshot?.sections.find(s=>s.id===title.toLowerCase()));
</script>
<svelte:head><title>{title} · Infrastructure</title></svelte:head>
<div class="page-title"><div><p class="eyebrow">PRIVATE WORKSPACE</p><h1>{title}</h1><p class="muted">Read-only evidence · No synthetic fallback</p></div><button onclick={refresh} disabled={status==='loading'}>Refresh evidence</button></div>
{#if status==='loading'}
  <div class="notice" role="status"><strong>Checking API access</strong><span>No evidence loaded.</span></div>
{:else if status==='denied'}
  <div class="notice" role="alert"><strong>Access denied</strong><span>Reload through your authorized Cloudflare Access session. No private evidence loaded.</span></div>
{:else if status==='error'}
  <div class="notice" role="alert"><strong>API unavailable</strong><span>No private evidence loaded. Unknown is not zero.</span></div>
{:else if snapshot && section}
  <div class="notice" role="status"><strong>Authenticated read-only API</strong><span>Provider integration not connected. Execution blocked.</span></div>
  <section><h2>Evidence</h2><MetricTable label="Private evidence" rows={[
    {metric:'Provider connection',value:'Not connected',evidence:'Rust API · no observed records'},
    {metric:'Records',value:'Unknown',evidence:'No authenticated provider collection'},
    {metric:'Actual invoice',value:'Unknown',evidence:'No verified invoice'},
    {metric:'Incremental cash target',value:'$0',evidence:'Policy target only'},
    {metric:'New jobs',value:'Blocked',evidence:'Server policy · quota baseline incomplete'}
  ]}/></section>
  <section><h2>Records</h2><div class="empty"><strong>No provider records loaded</strong><p class="muted">This does not mean there are no resources, jobs or costs.</p></div></section>
{/if}
