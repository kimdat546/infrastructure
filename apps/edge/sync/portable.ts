// Node 24 preflight for a clean operator environment. Only the reviewed Rust module can run.
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {gunzipSync} from 'node:zlib';
import {preflight} from './preflight.ts';

const digest='f12e1429825cecec67f19f75058d57da67643a2a6fd452781ec7785d2c84b142';

async function main(){
  const input=readFileSync(0);
  if(input.byteLength>110000) throw Error();
  const {compressed,sample}=JSON.parse(input.toString('utf8'));
  const bytes=gunzipSync(Buffer.from(compressed,'base64'),{maxOutputLength:200000});
  if(createHash('sha256').update(bytes).digest('hex')!==digest) throw Error();
  if(!Array.isArray(sample.rows)||sample.rows.length!==30 ||
     !Array.isArray(sample.inventory)||sample.inventory.length!==25) throw Error();
  const t=sample.inventory[0];
  const days=sample.rows.map((r:any,i:number)=>{
    const day=t-t%86400-(30-i)*86400;
    if(r.dimensions.date!==new Date(day*1000).toISOString().slice(0,10)) throw Error();
    return [day,r.sum.requests,r.sum.errors,r.sum.subrequests];
  });
  const record={inventory:sample.inventory,days};
  await preflight(record,bytes);
  process.stdout.write(JSON.stringify(record));
}
main().catch(()=>{
  console.error('Release or evidence verification failed. No record prepared.');
  process.exitCode=1;
});
