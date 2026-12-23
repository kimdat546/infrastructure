<script lang="ts">
  import {onMount} from 'svelte';
  import {beforeNavigate} from '$app/navigation';
  import Machines from './Machines.svelte';
  import AuditLog from './AuditLog.svelte';
  import {ict,age} from './dashboard-time';
  import GithubBilling from './GithubBilling.svelte';
  import {DashboardHttpError,privateView,type BillingView} from './github-billing';
  import StorageActivity from './StorageActivity.svelte';
  import DailyReference from './DailyReference.svelte';
  import TrafficHistory from './TrafficHistory.svelte';
  import MetricTable from './MetricTable.svelte';
  import {decode,type Snapshot,type Inventory,type Providers,type Measured,type Historical,type Compared} from './private-api';
  let {title}:{title:string}=$props();
  // Cold inventory has 25 s; the negotiated FinOps read can then take up to
  // 10 s. Its deadline must not mask an otherwise valid inventory response.
  const refreshBudget=$derived(title==='FinOps'?35_000:25_000);
  const timeoutMs=$derived(refreshBudget+5_000), retryDelay=1_000;
  let status=$state<'loading'|'retrying'|'ready'|'denied'|'timeout'|'invalid'|'error'|'network'>('loading');
  let pending=$derived(status==='loading'||status==='retrying');
  let snapshot=$state<Snapshot|null>(null);
  let request:AbortController|undefined;
  let billing=$state<BillingView>({state:'not_connected'});
  let expiry:ReturnType<typeof setTimeout>|undefined;
  function clearEvidence(){snapshot=null;billing={state:'not_connected'};clearTimeout(expiry);}
  function checkExpiry(){
    if (billing.state==='ready' && Date.now()>=billing.expiresAt){clearEvidence();status='denied';}
  }
  function cancel(){
    request?.abort();
    request=undefined;
    clearEvidence();
    status='loading';
  }
  async function refresh(){
    if(request)return;
    const controller=new AbortController();
    request=controller;
    status='loading';clearEvidence();
    const deadline=performance.now()+timeoutMs;
    const timer=setTimeout(()=>controller.abort(),timeoutMs);
    const read=()=>privateView(title==='FinOps',controller.signal,decode);
    try{
      const result=await read().catch(async error=>{
        // With redirect:error a fetch rejection can be Access login. Retry only
        // explicit transient responses and only if a full refresh still fits.
        if(!(error instanceof DashboardHttpError) || !error.retryable || controller.signal.aborted ||
            deadline-performance.now()<retryDelay+refreshBudget)throw error;
        status='retrying';
        await new Promise<void>(resolve=>{
          const retry=setTimeout(resolve,retryDelay);
          controller.signal.addEventListener('abort',()=>{clearTimeout(retry);resolve();},{once:true});
        });
        if(controller.signal.aborted || deadline-performance.now()<refreshBudget)throw error;
        return read();
      });
      if(request!==controller)return;
      if(controller.signal.aborted || performance.now()>=deadline){status='timeout';return;}
      snapshot=result.snapshot;billing=result.billing;status='ready';
      if (billing.state==='ready') {
        expiry=setTimeout(checkExpiry,Math.max(0,billing.expiresAt-Date.now()));
        checkExpiry();
      }
    }
    catch(e){
      if(request!==controller)return;
      if(controller.signal.aborted || performance.now()>=deadline)status='timeout';
      else if(e instanceof Error && e.message==='Access denied')status='denied';
      else if(e instanceof DashboardHttpError)status='error';
      else if(e instanceof TypeError)status='network';
      else status='invalid';
    }
    finally{
      clearTimeout(timer);
      if(request===controller)request=undefined;
    }
  }
  beforeNavigate(({from,to,willUnload})=>{
    if(willUnload || from?.url.pathname!==to?.url.pathname)cancel();
  });
  onMount(()=>{
    void refresh();
    function restored(e:PageTransitionEvent){if(e.persisted)void refresh();else checkExpiry();}
    window.addEventListener('pageshow',restored);
    window.addEventListener('pagehide',cancel);
    document.addEventListener('visibilitychange',checkExpiry);
    return ()=>{
      cancel();
      window.removeEventListener('pageshow',restored);
      window.removeEventListener('pagehide',cancel);
      document.removeEventListener('visibilitychange',checkExpiry);
    };
  });
  function inventoryRows(title:string,data:Inventory|Providers|Measured|Historical|Compared){
    const row=(metric:string,value:string,evidence:string)=>({metric,value,evidence});
    const rows=[];
    if(title==='Resources'){
      const labels={workers:'Worker scripts',pages:'Pages projects',d1:'D1 databases',r2:'R2 buckets',zones:'DNS zones',access:'Access applications',tunnels:'Tunnels'};
      for(const [key,label] of Object.entries(labels)){
        const n=data.counts[key as keyof Inventory['counts']];
        rows.push(row(label,n===null?'Unknown':n.toLocaleString('en-US'),'Cloudflare inventory'));
      }
      if('github' in data){
        const g=data.github;
        rows.push(row('GitHub repositories',String(g.total),'Owner inventory'),row('Public repositories',String(g.public),'GitHub'),
          row('Private repositories',String(g.private),'GitHub'),row('Archived repositories',String(g.archived),'Included in total'));
        const v=data.vercel;
        if(v.projects!==null)for(const [k,label] of Object.entries({projects:'Projects',ready:'Latest build ready',failed:'Failed builds',missing:'No deployment',other:'Other states'})){
          rows.push(row('Vercel · '+label,String(v[k as keyof typeof v]),'Connected team'));
        }
      }
    }else if(title==='FinOps'&&'billing' in data){
      const b=data.billing,labels={denied:'Access denied',not_found:'No report',unknown:'Unknown',readable:'Readable'};
      rows.push(row('Subscriptions returned by Cloudflare API',b.subscriptions===null?'Unknown':String(b.subscriptions),'Account endpoint records, not Billing page line items or domain count'),
        row('Billing usage API',labels[b.usage],'Cloudflare billing'));
      if(b.credits!=='unknown')rows.push(row('Cloudflare credits API',labels[b.credits],'Access status, not a balance'));
      if(data.vercel.projects!==null&&b.costs!=='unknown')rows.push(row('Vercel costs API',labels[b.costs],'Access status, not a charge'));
    }
    return rows;
  }
</script>
<svelte:head><title>{title} · Infrastructure</title></svelte:head>
<div class="page-title"><div><p class="eyebrow">PRIVATE WORKSPACE</p><h1>{title}</h1></div><button onclick={refresh} disabled={pending}>Refresh evidence</button></div>
{#if pending}
  <div class="notice" role="status">
    <strong>{status==='retrying'?'Retrying once after a temporary API error':'Checking API access'}</strong>
    <span>Waiting for provider data. A fresh snapshot can take up to {timeoutMs/1000} seconds in total.</span>
  </div>
{:else if status==='denied'}
  <div class="notice" role="alert"><strong>Access denied</strong><span>Reload through your authorized Cloudflare Access session. No private evidence loaded.</span></div>
{:else if status==='timeout'}
  <div class="notice" role="alert"><strong>API request timed out</strong><span>No evidence loaded after {timeoutMs/1000} seconds. Try Refresh evidence.</span></div>
{:else if status==='error'||status==='invalid'||status==='network'}
  <div class="notice" role="alert"><strong>API unavailable</strong>
    <span>{status==='invalid'?'Invalid API response.':status==='network'?'Check your connection and Access session.':'The API returned an error.'} No private evidence loaded.</span>
  </div>
{:else if snapshot}
  {#if title==='Overview'&&snapshot.schema_version!==1}<Machines overview={snapshot}/>{/if}
  {#if snapshot.schema_version!==1}
    <div class="notice" role="status">
      <strong>{snapshot.schema_version!==2?'Provider inventory':'Cloudflare inventory'} · {snapshot.stale?'Stale':'Snapshot'}</strong>
      <span>Collected {ict(snapshot.observed_unix)} · {age(snapshot.observed_unix,Date.now()/1000)}. Provider APIs refresh at most hourly.</span>
    </div>
  {:else}
    <div class="notice" role="status"><strong>Authenticated read-only API</strong><span>No provider records loaded. Resource counts and costs are unknown.</span></div>
  {/if}
  {#if snapshot.schema_version===1}
    {#if title==='FinOps'}<GithubBilling view={billing}/>{/if}
  {:else if title==='Machines'}
    <Machines/>
  {:else if title==='Activity'}
    <AuditLog/>
  {:else if title==='Resources'}
    <section><h2>Resource inventory</h2><MetricTable label="Resources evidence" rows={inventoryRows(title,snapshot)}/></section>
  {:else if title==='Overview'}
    <p><strong>Workers traffic</strong> · {#if 'traffic' in snapshot}{snapshot.traffic.account.requests.toLocaleString('en-US')} requests · {snapshot.traffic.account.errors} errors · {new Date(snapshot.traffic.start*1000).toISOString().slice(0,10)} UTC{:else}Unknown{/if} · <a href="/finops/">Workers traffic in FinOps →</a></p>
  {:else if title==='FinOps'}
    <GithubBilling view={billing}/>
    {#if billing.state==='ready'}<p class="muted">Monthly usage read {ict(Date.parse(billing.summary.collected_at)/1000)} · {age(Date.parse(billing.summary.collected_at)/1000,Date.now()/1000)}.</p>{/if}
    {#if snapshot.schema_version===6}<DailyReference data={snapshot}/>{/if}
    {#if 'days' in snapshot}<TrafficHistory days={snapshot.days}/>{/if}
    {#if 'traffic' in snapshot}
      <p class="muted">Workers analytics · {new Date(snapshot.traffic.start*1000).toISOString().slice(0,10)} · 00:00–{new Date(snapshot.traffic.end*1000).toISOString().slice(11,16)} UTC · Estimated usage, not a bill.</p>
    {/if}
    <StorageActivity/>
    <section><h2>Provider billing</h2><MetricTable label="FinOps evidence" rows={inventoryRows(title,snapshot)}/></section>
    <p class="muted">Invoice, available credits and Actions balance are unknown. An API access status does not establish a balance.</p>
  {/if}
{/if}
