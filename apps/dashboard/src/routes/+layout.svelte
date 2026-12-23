<script lang="ts">
  import '../app.css';
  import PrivateWorkspace from '../lib/PrivateWorkspace.svelte';
  const privateBuild = import.meta.env.VITE_INFRA_PRIVATE === '1';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { dev } from '$app/env';
  import { registerPwa } from '../lib/pwa';
  import type { Snippet } from 'svelte';
  let { children }: { children: Snippet } = $props();
  let theme = $state('system');
  let collapsed = $state(false);
  let search = $state('');
  let palette: HTMLDialogElement;
  let opener: HTMLButtonElement;
  const demoLinks = [
    {label:'Overview', icon:'grid', href:'/'}, {label:'Compute',icon:'cpu',href:'/compute/'},
    {label:'Machines',icon:'server',href:'/machines/'}, {label:'Projects',icon:'folder',href:'/projects/'},
    {label:'Network',icon:'network',href:'/network/'}, {label:'FinOps',icon:'wallet',href:'/finops/'},
    {label:'Activity',icon:'activity',href:'/activity/'}, {label:'Policies',icon:'shield',href:'/policies/'}
  ];
  const links=privateBuild?[demoLinks[0],demoLinks[2],{label:'Resources',icon:'folder',href:'/resources/'},demoLinks[5],demoLinks[6]]:demoLinks;
  const aliases:Record<string,string>={'/compute/':'/resources/','/projects/':'/resources/','/network/':'/resources/','/policies/':'/'};
  const destination=$derived(privateBuild?aliases[page.url.pathname]:undefined);
  $effect(()=>{if(destination)void goto(destination,{replaceState:true});});
  const currentLabel = $derived(links.find(l=>l.href===page.url.pathname)?.label ?? 'Workspace');
  const icons: Record<string,string> = {grid:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',cpu:'M7 7h10v10H7z M10 3v4 M14 3v4 M10 17v4 M14 17v4 M3 10h4 M3 14h4 M17 10h4 M17 14h4',server:'M3 4h18v6H3z M3 14h18v6H3z M7 7h1 M7 17h1',folder:'M3 5h7l2 3h9v12H3z',network:'M9 3h6v5H9z M3 16h6v5H3z M15 16h6v5h-6z M12 8v4 M6 16v-4h12v4',wallet:'M3 5h17v15H3z M20 11h-6v5h6',activity:'M2 12h5l3-8 4 16 3-8h5',shield:'M12 3l8 3v6c0 5-8 9-8 9s-8-4-8-9V6z'};
  onMount(()=>{try{const saved=localStorage.getItem('infra-theme');if(saved==='light'||saved==='dark')theme=saved;}catch{}});
  $effect(()=>{document.documentElement.dataset.theme=theme;try{localStorage.setItem('infra-theme',theme);}catch{}});
  let applyUpdate = $state<(()=>void)|null>(null);
  let updating = $state(false);
  onMount(()=>dev?undefined:registerPwa({onUpdate:(apply)=>{applyUpdate=apply;}}));
  // Standalone status bar follows the in-app theme choice, not only the system scheme.
  $effect(()=>{const colors:Record<string,string>={light:'#F7F6EE',dark:'#292C27'};for(const m of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')){const own=m.media.includes('dark')?'#292C27':'#F7F6EE';m.content=colors[theme]??own;}});
  function reloadForUpdate(){if(!applyUpdate||updating)return;updating=true;applyUpdate();}
  function openPalette(){ search=''; palette.showModal(); }
  function shortcut(e:KeyboardEvent){if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();if(!palette.open)openPalette();}}
  function select(href:string){palette.close();void goto(href);}
</script>
<svelte:head>
  {#if privateBuild}<meta name="infra-build" content="private-read-only" />{/if}
</svelte:head>
<svelte:window onkeydown={shortcut}/>
<a class="skip" href="#main">Skip to content</a>
<div class:collapsed class="shell">
  <aside>
    <div class="identity"><span class="brand-mark" aria-hidden="true">▦</span><div class="brand-text"><strong>Infrastructure</strong><small>CONTROL CENTER</small></div></div>
    <button class="collapse" type="button" aria-label={collapsed?'Expand navigation':'Collapse navigation'} aria-expanded={!collapsed} onclick={()=>collapsed=!collapsed}>{collapsed?'»':'«'}</button>
    <div class="nav-label">WORKSPACE</div>
    <nav aria-label="Main navigation">
      {#each links as link}
          <a href={link.href} class:active={page.url.pathname===link.href} aria-current={page.url.pathname===link.href?'page':undefined} title={link.label}><svg viewBox="0 0 24 24" aria-hidden="true"><path d={icons[link.icon]}/></svg><span>{link.label}</span></a>
      {/each}
    </nav>
    <div class="sidebar-bottom"><span aria-hidden="true">◉</span><span>Read-only workspace</span></div>
  </aside>
  <div class="workspace">
    <header class="toolbar"><span class="breadcrumb">Workspace / {currentLabel}</span><div class="toolbar-actions"><button type="button" bind:this={opener} onclick={openPalette}>Find page <kbd>⌘ K</kbd></button><label>Theme <select bind:value={theme}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></label></div></header>
    <main id="main">{#if destination}<p>Moved to <a href={destination}>{destination}</a>.</p>{:else if privateBuild}{#key currentLabel}<PrivateWorkspace title={currentLabel}/>{/key}{:else}{@render children()}{/if}</main>
    <footer>Infrastructure · Contract v1 · {privateBuild ? "Read-only · Jobs disabled" : "Synthetic preview only"}</footer>
  </div>
</div>
{#if applyUpdate}
  <div class="update-prompt" role="status" aria-live="polite">
    <span><strong>New version available.</strong> Reload to use it.</span>
    <button type="button" class="primary" disabled={updating} onclick={reloadForUpdate}>{updating?'Reloading…':'Reload'}</button>
    <button type="button" disabled={updating} onclick={()=>applyUpdate=null}>Later</button>
  </div>
{/if}
<dialog bind:this={palette} onclose={()=>opener?.focus()} aria-labelledby="palette-title">
  <div class="dialog-head"><h2 id="palette-title">Find a page</h2><button type="button" onclick={()=>palette.close()}>Close</button></div>
  <label>Search pages <input bind:value={search} placeholder="Find a workspace page" /></label>
  <div class="palette-list">{#each links.filter(l=>l.label.toLowerCase().includes(search.toLowerCase())) as l}<button type="button" onclick={()=>select(l.href)}>{l.label}</button>{:else}<p>No matching pages.</p>{/each}</div>
</dialog>
