<script lang="ts">
 import '../app.css';
 import {onMount,type Snippet} from 'svelte';
 import {registerPwa} from '../lib/pwa';
 import {dev} from '$app/env';
 let {children}:{children:Snippet}=$props();
 let apply=$state<(()=>void)|null>(null);
 onMount(()=>dev?undefined:registerPwa({onUpdate:f=>{apply=f}}));
</script>
<svelte:head>{#if import.meta.env.VITE_INFRA_PRIVATE==='1'}<meta name="infra-build" content="private-read-only" />{/if}</svelte:head>
<a class="skip" href="#main">Đến nội dung chính</a>
{@render children()}
{#if apply}<div class="update-prompt" role="status">Có phiên bản mới. <button onclick={()=>apply?.()}>Tải lại</button><button onclick={()=>apply=null}>Để sau</button></div>{/if}
