// Emit a self-contained connector bridge from a pinned, reviewed checkout.
// No credentials, database identity or observation data are embedded.
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
const source=(name:string)=>stripTypeScriptTypes(readFileSync('apps/edge/sync/'+name+'.ts','utf8'))
  .replace(/^export (async )?function /gm,'$1function ');
const queries=Object.fromEntries([['history','history'],['today','traffic'],['d1','sync/d1-usage']].map(([key,file])=>[
  key,readFileSync('apps/edge/'+file+'.graphql','utf8')
]));
process.stdout.write('((host)=>{\n'+source('refresh')+'\n'+source('operator')+
  '\nreturn operate({...host,queries:'+JSON.stringify(queries)+'},syncOnce);})');
