<script lang="ts">
  import {onMount} from 'svelte';
  import Machines from './Machines.svelte';
  import GithubBilling from './GithubBilling.svelte';
  import {privateView,type BillingView} from './github-billing';
  import StorageActivity from './StorageActivity.svelte';
  import DailyReference from './DailyReference.svelte';
  import TrafficHistory from './TrafficHistory.svelte';
  import MetricTable from './MetricTable.svelte';
  import {decode,type Snapshot,type Inventory,type Providers,type Measured,type Historical,type Compared} from './private-api';
  let {title}:{title:string}=$props();
  let status=$state<'loading'|'ready'|'denied'|'error'>('loading');
  let snapshot=$state<Snapshot|null>(null);
  let request:AbortController|undefined;
  let billing=$state<BillingView>({state:'not_connected'});
  let expiry:ReturnType<typeof setTimeout>|undefined;
  function clearEvidence(){snapshot=null;billing={state:'not_connected'};clearTimeout(expiry);}
  function checkExpiry(){
    if (billing.state==='ready' && Date.now()>=billing.expiresAt){clearEvidence();status='denied';}
  }
  async function refresh(){
    request?.abort();const controller=new AbortController();request=controller;
    status='loading';clearEvidence();
    const timer=setTimeout(()=>controller.abort(),5000);
    try{
      const result=await privateView(title==='FinOps',controller.signal,decode);
      if(request!==controller)return;
      snapshot=result.snapshot;billing=result.billing;status='ready';
      if (billing.state==='ready') {
        expiry=setTimeout(checkExpiry,Math.max(0,billing.expiresAt-Date.now()));
        checkExpiry();
      }
    }
    catch(e){if(request!==controller)return;status=e instanceof Error&&e.message==='Access denied'?'denied':'error';}
    finally{clearTimeout(timer);}
  }
  onMount(()=>{
    void refresh();
    function restored(e:PageTransitionEvent){if(e.persisted)void refresh();else checkExpiry();}
    window.addEventListener('pageshow',restored);
    document.addEventListener('visibilitychange',checkExpiry);
    return ()=>{
      const previous=request;request=undefined;previous?.abort();clearTimeout(expiry);
      window.removeEventListener('pageshow',restored);
      document.removeEventListener('visibilitychange',checkExpiry);
    };
  });
  function inventoryRows(name:string,data:Inventory|Providers|Measured|Historical|Compared,observed:string) {
    const c=data.counts;
    const row=(metric:string,value:string,evidence:string)=>({metric,value,evidence});
    const count=(metric:string,key:keyof Inventory['counts'])=>row(metric,c[key]?.toLocaleString('en-US')??'Unknown','Cloudflare API');
    const workers=count('Worker scripts','workers'),pages=count('Pages projects','pages');
    const network=[count('DNS zones','zones'),count('Access applications','access'),count('Tunnels','tunnels')];
    const invoice=row('Actual invoice','Unknown','Billing data unavailable');
    const jobs=row('New jobs','Blocked','Quota baseline incomplete');
    const projects=[],overview=[],finops=[],activity=[];
    const trafficRows=[];
    if(data.schema_version===4 || data.schema_version===5 || data.schema_version===6){
      const {account:a,dashboard:d}=data.traffic;
      const metric=(key:string,n:number,scope:string)=>row(key,n.toLocaleString('en-US'),scope);
      const total=metric('Worker requests',a.requests,'Cloudflare Analytics · account');
      const errors=metric('Worker errors',a.errors,'All Workers');
      const dashboard=metric('Dashboard requests',d.requests,'Included in account total');
      trafficRows.push(total,errors,metric('Worker subrequests',a.subrequests,'All Workers'),dashboard,
        metric('Dashboard errors',d.errors,'infra-dashboard'),metric('Dashboard subrequests',d.subrequests,'infra-dashboard'));
      finops.push(total);
      overview.push(total,errors);
      activity.push(dashboard,metric('Dashboard errors',d.errors,'infra-dashboard'));
    } else {
      trafficRows.push(row('Worker requests','Unknown','Usage unavailable'));
    }
    if(data.schema_version!==2){
      const {github:g,vercel:v,billing:b}=data;
      const repo=row('GitHub repositories',String(g.total),'Repositories owned by the account');
      // Live Worker data has no deployment source: every deployment count is null (unknown, not zero).
      const n=(x:number|null)=>x===null?'Unknown':String(x);
      const none='No deployment source connected';
      const sites=row('Vercel projects',n(v.projects),v.projects===null?none:'Connected team');
      const ready=row('Latest production builds ready',v.projects===null?'Unknown':v.ready+' / '+v.projects,v.projects===null?none:'Vercel · one latest build per project');
      const failed=row('Production build errors',n(v.failed),v.projects===null?none:'Latest attempt per project · uptime unknown');
      overview.push(repo,sites,ready,failed);
      projects.push(repo,row('Public repositories',String(g.public),'GitHub'),row('Private repositories',String(g.private),'GitHub'),
        row('Archived repositories',String(g.archived),'Included in repository total'),sites,ready,failed,
        row('No production deployment',n(v.missing),'Vercel'),row('Other build states',n(v.other),'Includes queued or canceled builds'));
      const labels={denied:'Access denied',not_found:'No report',unknown:'Unknown',readable:'Readable'};
      finops.push(row('Cloudflare subscriptions',b.subscriptions===null?'Unknown':String(b.subscriptions),'Subscription count only'),
        row('Billing usage API',labels[b.usage],'Cloudflare billing'),row('Cloudflare credits',labels[b.credits],'Credits API access'),
        row('Vercel charges',labels[b.costs],'Current month at collection time'),
        row('GitHub Actions balance','Unknown','No verified quota balance'));
      activity.push(ready,failed);
    }
    switch (name) {
      case 'Compute':return [workers,...trafficRows,row('GitHub Actions quota','Unknown','No verified balance'),jobs];
      case 'Machines':return [];
      case 'Projects':return [...projects,pages,workers,count('D1 databases','d1'),count('R2 buckets','r2')];
      case 'Network':return network;
      case 'FinOps':return [invoice,...finops,row('Incremental cash target','$0','Policy target only'),row('Available credits','Unknown','No verified balance'),jobs];
      case 'Activity':return [row('Inventory collected',observed,data.schema_version!==2?'Provider APIs':'Cloudflare API'),...activity,row('Event stream','Disconnected','No live feed')];
      case 'Policies':return [row('Dashboard access','Read only','Owner session'),jobs,row('Paid overage','Blocked','Cost policy')];
      default:return [...overview,workers,pages,count('D1 databases','d1'),count('R2 buckets','r2'),...network,invoice];
    }
  }
  let section=$derived(snapshot?.schema_version===1 && snapshot.sections.find(s=>s.id===title.toLowerCase()));
</script>
<svelte:head><title>{title} · Infrastructure</title></svelte:head>
<div class="page-title"><div><p class="eyebrow">PRIVATE WORKSPACE</p><h1>{title}</h1><p class="muted">Read-only workspace · Jobs disabled</p></div><button onclick={refresh} disabled={status==='loading'}>Refresh evidence</button></div>
{#if status==='loading'}
  <div class="notice" role="status"><strong>Checking API access</strong><span>No evidence loaded.</span></div>
{:else if status==='denied'}
  <div class="notice" role="alert"><strong>Access denied</strong><span>Reload through your authorized Cloudflare Access session. No private evidence loaded.</span></div>
{:else if status==='error'}
  <div class="notice" role="alert"><strong>API unavailable</strong><span>No private evidence loaded. Unknown is not zero.</span></div>
{:else if snapshot && snapshot.schema_version!==1}
  {@const observed=new Date(snapshot.observed_unix*1000).toISOString().replace('T',' ').replace('.000Z',' UTC')}
  {@const rows=inventoryRows(title,snapshot,observed)}
  <div class="notice" role="status">
    <strong>{snapshot.schema_version!==2?'Provider inventory':'Cloudflare inventory'} · {snapshot.stale?'Stale':'Snapshot'}</strong>
    <span>Collected {observed}. The Worker re-reads provider APIs at most hourly.</span>
  </div>
  {#if title==='FinOps'}<GithubBilling view={billing}/>{/if}
  {#if snapshot.schema_version!==2 && title==='Overview'}
    <section class="totals" aria-label="Provider summary">
      <a href="/projects/"><span>GitHub</span><strong>{snapshot.github.total}</strong><small>Repositories · {snapshot.github.private} private</small></a>
      <a href="/compute/"><span>Cloudflare</span><strong>{snapshot.counts.workers??'Unknown'}</strong><small>Worker scripts</small></a>
      <a href="/projects/"><span>Vercel</span><strong>{snapshot.vercel.projects===null?'Unknown':snapshot.vercel.ready+' / '+snapshot.vercel.projects}</strong><small>Latest production builds ready</small></a>
    </section>
  {/if}
  {#if snapshot.schema_version===6 && ['Overview','Compute','FinOps'].includes(title)}
    <DailyReference data={snapshot}/>
  {/if}
  {#if (snapshot.schema_version===5 || snapshot.schema_version===6) && ['Overview','Compute','FinOps'].includes(title)}
    <TrafficHistory days={snapshot.days}/>
  {/if}
  {#if (snapshot.schema_version===4 || snapshot.schema_version===5 || snapshot.schema_version===6) && ['Overview','Compute','FinOps','Activity'].includes(title)}
    {@const windowStart=new Date(snapshot.traffic.start*1000).toISOString().slice(0,10)}
    {@const windowEnd=new Date(snapshot.traffic.end*1000).toISOString().slice(11,16)}
    <p class="muted">Workers analytics · {windowStart} · 00:00–{windowEnd} UTC · Estimated traffic only. Billed usage is unknown.</p>
  {/if}
  {#if title==='Machines'}
    <Machines/>
  {:else}
    {#if title==='FinOps' || title==='Activity'}
      {#key title}<StorageActivity activity={title==='Activity'}/>{/key}
    {/if}
    <section><h2>{title==='Overview'?'Resources':title+' evidence'}</h2>
    <MetricTable label={title+' evidence'} {rows}/>
  </section>
  {/if}
  <section><h2>Execution policy</h2>
    <div class="empty"><strong>New jobs blocked</strong><p class="muted">Quota and actual spend have not been verified. Resource counts do not establish cost.</p></div>
  </section>
{:else if snapshot && section}
  <div class="notice" role="status"><strong>Authenticated read-only API</strong><span>Provider integration not connected. Execution blocked.</span></div>
  {#if title==='FinOps'}<GithubBilling view={billing}/>{/if}
  <section><h2>Evidence</h2><MetricTable label="Private evidence" rows={[
    {metric:'Provider connection',value:'Not connected',evidence:'Rust API · no observed records'},
    {metric:'Records',value:'Unknown',evidence:'No authenticated provider collection'},
    {metric:'Actual invoice',value:'Unknown',evidence:'No verified invoice'},
    {metric:'Incremental cash target',value:'$0',evidence:'Policy target only'},
    {metric:'New jobs',value:'Blocked',evidence:'Server policy · quota baseline incomplete'}
  ]}/></section>
  <section><h2>Records</h2><div class="empty"><strong>No provider records loaded</strong><p class="muted">This does not mean there are no resources, jobs or costs.</p></div></section>
{/if}

<style>
  .totals{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px;margin:18px 0}
  .totals a{display:grid;gap:5px;padding:12px 14px;text-decoration:none;background:var(--surface);color:var(--text);border:1px solid var(--border);border-bottom:3px solid var(--edge);border-radius:7px}
  .totals a:hover{border-color:var(--focus)}
  .totals strong{font-size:24px;font-variant-numeric:tabular-nums}
  .totals span{font-weight:600}.totals small{color:var(--muted)}
  @media(max-width:720px){.totals{grid-template-columns:1fr;gap:7px}.totals a{grid-template-columns:1fr auto;gap:2px;padding:9px 12px}.totals strong{grid-row:1/3;grid-column:2;align-self:center;font-size:20px}}
</style>
