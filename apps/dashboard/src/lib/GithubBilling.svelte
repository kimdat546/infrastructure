<script lang="ts">
  import {displayNumber,type Amounts,type BillingView} from './github-billing';
  let {view}:{view:BillingView}=$props();
  const metrics:{key:keyof Amounts;label:string}[]=[
    {key:'gross_amount',label:'Gross usage'},{key:'discount_amount',label:'Discounts'},
    {key:'net_amount',label:'Reported net'}
  ];
  const report=$derived(view.state==='ready'?view.summary:null);
</script>

<section class="billing" aria-labelledby="gh-billing-title">
  <p class="eyebrow">GITHUB · BILLING</p>
  <h2 id="gh-billing-title">Monthly account usage</h2>
  {#if report && view.state==='ready'}
    <p><strong>{report.period}</strong> · Personal account: <span class="account">{report.account}</span></p>
    <p class="muted">GitHub usage summary · Collected <time datetime={report.collected_at}>{report.collected_at}</time>
      · <strong>{view.stale?'Stale at refresh (24h+)':'Under 24h at refresh'}</strong></p>
  {:else}
    <p>{view.state==='unavailable'?(view.reason?'Unknown ('+view.reason+').':'No verified monthly summary.'):'Private monthly billing feed not connected.'}
      Account, billing month and collection time are unknown.</p>
  {/if}
  <dl>
    {#each metrics as m}
      <div><dt>{m.label}</dt><dd class:unknown={!report}>{report ? displayNumber(report[m.key]) : 'Unknown'}</dd></div>
    {/each}
  </dl>
  {#if report && !report.amounts_reconcile}
    <p role="note">GitHub’s reported amounts do not reconcile. They may have been updated at different times.</p>
  {/if}
  <p class="muted">Currency unknown. These are provider usage amounts, not an invoice,
    remaining quota, or a project cost. Zero net does not mean zero usage.</p>
  {#if report}
    <details>
      <summary>Usage by SKU ({report.groups.length})</summary>
      <p class="muted">Quantities use each SKU’s own unit. These rows make up the totals above.</p>
      <p class="table-hint muted">Scroll the table horizontally to see all amounts.</p>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard access to horizontally scrolling table.) -->
      <div role="region" aria-label="Scrollable SKU breakdown" class="table-scroll" tabindex="0">
        <table><caption class="sr-only">GitHub monthly personal account usage by product, SKU and unit</caption>
          <thead><tr><th scope="col">Product / SKU</th><th scope="col">Quantity</th><th scope="col">Unit</th>
            {#each metrics as m}<th scope="col">{m.label}</th>{/each}</tr></thead>
          <tbody>{#each report.groups as group}
            <tr><th scope="row">{group.product}<small>{group.sku}</small></th>
              <td class="mono">{displayNumber(group.quantity)}</td><td>{group.unit_type}</td>
              {#each metrics as m}<td class="mono">{displayNumber(group[m.key])}</td>{/each}
            </tr>
          {/each}</tbody>
        </table>
      </div>
    </details>
  {/if}
</section>

<style>
  .billing{background:var(--surface);border:1px solid var(--border);border-radius:8px;padding:14px}
  .account,time,dd,small{overflow-wrap:anywhere}
  dl{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));margin:12px 0;gap:1px;background:var(--border);border:1px solid var(--border);border-radius:6px;overflow:hidden}
  dl div{background:var(--surface);padding:8px 12px}
  dt,small{color:var(--muted);font-size:12px}dd{margin:2px 0 0;font:600 18px/1.4 ui-monospace,monospace}
  small{display:block}details{margin-bottom:0}.table-scroll{margin-top:8px}
  @media(max-width:640px){dl{grid-template-columns:1fr}dl div{display:flex;align-items:baseline;justify-content:space-between;gap:12px}dd{font-size:15px;text-align:right;min-width:0}}
</style>
