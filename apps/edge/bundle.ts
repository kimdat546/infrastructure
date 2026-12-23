// Keep a single ES module per target, preserving the dashboard's three-module release.
import {createRequire} from 'node:module';
import {resolve} from 'node:path';
const {rolldown}=createRequire(resolve('apps/dashboard/package.json'))('rolldown');
for(const [input,file] of [['apps/edge/worker.ts','target/edge/worker.js'],['apps/telemetry/receiver.ts','target/telemetry/receiver.js']]){
  const build=await rolldown({input,external:['./assets.js','./api.wasm'],platform:'neutral',moduleTypes:{'.graphql':'text'}});
  try{await build.write({file,format:'es'});}finally{await build.close();}
}
