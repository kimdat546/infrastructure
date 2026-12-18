// Run from the repository root with the reviewed binary and target/edge build.
// No shell, arguments containing data, inherited child diagnostics or temporary files.
import {spawnSync} from 'node:child_process';
import {readFileSync} from 'node:fs';

try {
  const source=readFileSync(0);
  if(source.length>32768) throw Error();
  const prepared=spawnSync('target/debug/prepare-observation',[],{
    input:source,timeout:5000,maxBuffer:8192
  });
  if(prepared.status!==0 || !prepared.stdout.length) throw Error();
  const preflight=spawnSync(process.execPath,['apps/edge/check-inventory.ts'],{
    input:prepared.stdout,timeout:10000,maxBuffer:8192
  });
  if(preflight.status!==0) throw Error();
  process.stdout.write(prepared.stdout);
} catch {
  console.error('Observation validation failed. Preserve the last verified row.');
  process.exitCode=1;
}
