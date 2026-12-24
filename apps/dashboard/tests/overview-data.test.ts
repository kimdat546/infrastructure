import assert from 'node:assert/strict';
import {test} from 'node:test';
import {decodeServices} from '../src/lib/overview-data.ts';
import {demoOverviewData} from '../src/lib/overview-fixture.ts';
import {decode} from '../src/lib/private-api.ts';
import {devices} from '../src/lib/operations.ts';
import {history} from '../src/lib/machine-history.ts';
const now=1798135000000,t=Math.floor(now/1000);
const valid=demoOverviewData(now);
test('synthetic records use the exact production decoders',()=>{
  assert.deepEqual(decode(valid.snapshot),valid.snapshot);
  assert.deepEqual(devices(valid.machines,t),valid.machines);
  assert.deepEqual(history(valid.history,t),valid.history);
  assert.deepEqual(decodeServices(valid.services,t),valid.services);
});
test('service records accept null evidence without substituting zero',()=>{
  const service={...valid.services!,actions:{private_minutes:null,compute_used_usd:null,compute_included_usd:null},ci:{state:null,finished_unix:null},backup:{last_success_unix:null}};
  assert.deepEqual(decodeServices(service,t),service);
});
test('services accept zero included USD and fractional values without inventing a quota',()=>{
  const service={...valid.services!,actions:{private_minutes:1.5,compute_used_usd:.125,compute_included_usd:0}};
  assert.deepEqual(decodeServices(service,t),service);
});
test('service observation is oldest source; newer individual timestamps are valid',()=>{
  const service={...valid.services!,observed_unix:t-180,backup:{last_success_unix:t+60},ci:{state:'success',finished_unix:t}};
  assert.deepEqual(decodeServices(service,t),service);
});
test('services reject extra fields, impossible dates, timestamp contradictions, bad counts and duplicate expiry IDs',()=>{
  const s=valid.services!;
  for(const bad of [
    null,{...s,extra:'private'},{...s,observed_unix:t+61},{...s,actions:{...s.actions,private_minutes:-1}},
    {...s,actions:{...s.actions,compute_used_usd:Infinity}}, {...s,actions:{...s.actions,compute_included_usd:NaN}},
    {...s,actions:{...s.actions,compute_used_usd:-.1}}, {...s,actions:{...s.actions,compute_included_usd:-.1}},
    {...s,actions:{private_minutes:0,included_minutes:0}}, {...s,actions:{...s.actions,extra:1}},
    {...s,actions:{private_minutes:null,compute_used_usd:0}},
    {...s,backup:{last_success_unix:t+61}},{...s,ci:{state:'unknown',finished_unix:null}},
    {...s,expiries:[{id:'hosting',date:'2027-02-29'}]},{...s,expiries:[{id:'hosting',date:'2027-01-01'},{id:'hosting',date:'2027-01-02'}]},
    {...s,expiries:[{id:'a\n',date:'2027-01-01'}]},{...s,expiries:[{id:'unexpected',date:'2027-01-01'}]}
  ])assert.throws(()=>decodeServices(bad,t),/Invalid/);
});

import {createOverviewData,type OverviewData} from '../src/lib/overview-data.ts';
test('controller keeps data offline, polls visible only, coalesces refresh and clears on denial',async context=>{
  context.mock.timers.enable({apis:['setTimeout','setInterval','Date'],now});
  const window=new EventTarget(),document=new EventTarget(),serviceWorker=new EventTarget();
  let visible=true,phase:'ready'|'offline'|'pending'|'denied'='ready',calls=0;
  const saved=Object.fromEntries(['window','document','navigator'].map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]));
  for(const [key,value] of Object.entries({window,document,navigator:{serviceWorker}}))Object.defineProperty(globalThis,key,{configurable:true,value});
  const gate=Promise.withResolvers<void>();let state:OverviewData|undefined;
  const data=demoOverviewData(now);
  const load:typeof fetch=async(input)=>{
    const path=String(input);
    if(path.endsWith('/dashboard')){
      calls++;
      if(phase==='offline'){throw new TypeError('Offline');}
      if(phase==='denied'){return new Response(null,{status:403});}
      if(phase==='pending')await gate.promise;
      return Response.json({inventory:data.snapshot,github_billing_view:{reason:'not_configured'}},{headers:{'cache-control':'private, no-store'}});
    }
    if(phase==='offline')throw new TypeError('Offline');
    return Response.json(path.endsWith('/machines')?data.machines:path.endsWith('/audit')?data.events:data.services);
  };
  const controller=createOverviewData(s=>state=s,{visible:()=>visible,fetcher:load});
  const stop=controller.start();
  const flush=async()=>{for(let n=0;n<12;n++)await new Promise<void>(resolve=>setImmediate(resolve));};
  try{
    await flush();assert.equal(state?.status,'ready');assert.equal(calls,1);
    phase='pending';context.mock.timers.tick(300000);assert.equal(calls,2);
    void controller.refresh();window.dispatchEvent(new Event('online'));assert.equal(calls,2);
    assert.deepEqual(state?.machines,data.machines);assert.equal(state?.pending,true);
    phase='ready';gate.resolve();await flush();
    visible=false;document.dispatchEvent(new Event('visibilitychange'));context.mock.timers.tick(300001);assert.equal(calls,2);
    visible=true;document.dispatchEvent(new Event('visibilitychange'));await flush();assert.equal(calls,3);
    phase='offline';context.mock.timers.tick(300000);await flush();assert.equal(state?.status,'offline');assert.deepEqual(state?.machines,data.machines);
    phase='ready';window.dispatchEvent(new Event('online'));await flush();assert.equal(state?.status,'ready');assert.equal(calls,5);
    phase='denied';await controller.refresh();assert.equal(state?.status,'denied');assert.equal(state?.machines,null);assert.equal(state?.snapshot,null);
  }finally{
    stop();for(const [key,desc] of Object.entries(saved))if(desc)Object.defineProperty(globalThis,key,desc);else Reflect.deleteProperty(globalThis,key);
    context.mock.timers.reset();
  }
});
test('stale provider read schedules at most one quick read for same observed record',async context=>{
  context.mock.timers.enable({apis:['setTimeout','setInterval','Date'],now});
  const window=new EventTarget(),document=new EventTarget(),serviceWorker=new EventTarget();
  const saved=Object.fromEntries(['window','document','navigator'].map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]));
  for(const [key,value] of Object.entries({window,document,navigator:{serviceWorker}}))Object.defineProperty(globalThis,key,{configurable:true,value});
  const old=demoOverviewData(now-3601000),state=old.snapshot!;
  let calls=0;
  const fetcher:typeof fetch=async path=>{
    if(String(path).endsWith('/dashboard')){calls++;return Response.json(state);}
    if(String(path).endsWith('/machines'))return Response.json(old.machines);
    if(String(path).endsWith('/services'))return Response.json(old.services);
    return Response.json([]);
  };
  const controller=createOverviewData(()=>{}, {visible:()=>true,fetcher});
  const stop=controller.start();
  const flush=async()=>{for(let n=0;n<12;n++)await new Promise<void>(resolve=>setImmediate(resolve));};
  try{
    await flush();assert.equal(calls,1);
    context.mock.timers.tick(29999);assert.equal(calls,1);
    context.mock.timers.tick(1);await flush();assert.equal(calls,2);
    context.mock.timers.tick(60000);await flush();assert.equal(calls,2);
  }finally{
    stop();for(const [key,desc] of Object.entries(saved))if(desc)Object.defineProperty(globalThis,key,desc);else Reflect.deleteProperty(globalThis,key);
    context.mock.timers.reset();
  }
});
