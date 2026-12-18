// Preflight only. Read one compact aggregate from stdin. Do not log the input.
import { readFileSync } from 'node:fs';
import { decode } from '../dashboard/src/lib/private-api.ts';

type Runtime = {
  memory: WebAssembly.Memory;
  push_day(...values:number[]):number;
  inventory(...values:number[]):bigint;
  dashboard(...values:number[]):bigint;
};

async function check() {
  let raw='';
  for await (const part of process.stdin) {
    raw+=part;
    if(raw.length>8192) throw Error();
  }
  const source=JSON.parse(raw);
  const legacy=Array.isArray(source);
  const values:unknown=legacy?source:source.inventory;
  const days=legacy?null:source.days;
  if(!legacy && (!Array.isArray(days) || days.length!==30 || source.inventory.length!==25)) throw Error();
  const now=Math.floor(Date.now()/1000);
  if(!Array.isArray(values) || ![19,25].includes(values.length) ||
     !values.every(Number.isSafeInteger) || values[0]>now || now-values[0]>600 ||
     !values.slice(1,19).every(n=>n>=-1 && n<=1_000_000) ||
     !values.slice(19).every(n=>n>=0 && n<=2_147_483_647)) throw Error();
  const wasm=await WebAssembly.compile(readFileSync('target/edge/api.wasm'));
  for(const version of (days?[2,3,4,5]:values.length===25?[2,3,4]:[2,3])) {
    const rust=new WebAssembly.Instance(wasm).exports as unknown as Runtime;
    if(version===5) {
      for(const day of days) {
        if(!Array.isArray(day) || day.length!==4 ||
           !day.every((n,i)=>Number.isSafeInteger(n) && n>=0 && n<=(i===0?0xffffffff:0x7fffffff)) ||
           rust.push_day(values[0],...day)!==1) throw Error();
      }
    }
    const packed=version===2
      ?rust.dashboard(values[0],now,...values.slice(1,8))
      :rust.inventory(values[0],now,...values.slice(1,19),version===5?2:Number(version===4),...values.slice(19));
    const size=Number(packed & 0xffffffffn);
    if(!size || size>32768) throw Error();
    const bytes=new Uint8Array(rust.memory.buffer,Number(packed>>32n),size);
    const result=decode(JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes)));
    if(result.schema_version!==version || result.schema_version===1 || result.stale ||
       result.policy.new_jobs_allowed || result.policy.actual_invoice_usd!==null) throw Error();
  }
  console.log('Inventory accepted for all supported clients');
}
check().catch(()=>{
  console.error('Inventory rejected. Keep the last verified version.');
  process.exitCode=1;
});
