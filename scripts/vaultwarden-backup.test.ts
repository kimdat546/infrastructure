import test,{before,after} from 'node:test';
import assert from 'node:assert/strict';
import {createHash,randomBytes} from 'node:crypto';
import {spawn,spawnSync} from 'node:child_process';
import {chmodSync,closeSync,copyFileSync,existsSync,lstatSync,mkdirSync,mkdtempSync,openSync,readFileSync,readdirSync,renameSync,rmSync,statSync,writeFileSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {DatabaseSync} from 'node:sqlite';

const project=resolve(import.meta.dirname,'..'),kit=join(project,'deploy/vaultwarden');
const marker='PRIVATE-QA-MARKER',rootDir=join(project,'.local'),digest=(body:Buffer)=>createHash('sha256').update(body).digest('hex');
let suite:string,cert:string,key:string,wrongKey:string,wrongCert:string;
const fake=join(project,'scripts','fixtures','vaultwarden-fake.ts');
function requireSuccess(cmd:string,args:string[]){
  const r=spawnSync(cmd,args,{cwd:project,encoding:'utf8'});
  assert.equal(r.error,undefined,cmd+' is required');
  assert.equal(r.status,0,(r.stderr+'\n'+r.stdout).slice(0,4000));
}
before(()=>{
  mkdirSync(rootDir,{recursive:true,mode:0o700});suite=mkdtempSync(join(rootDir,'vw-qa-'));chmodSync(suite,0o700);
  for(const name of ['one','two']){
    const priv=join(suite,name+'.key'),pub=join(suite,name+'.pem');
    requireSuccess('openssl',['req','-x509','-newkey','rsa:3072','-nodes','-days','1','-subj','/CN=offline-'+name,
      '-keyout',priv,'-out',pub]);
    chmodSync(priv,0o600);
  }
  cert=join(suite,'one.pem');key=join(suite,'one.key');wrongKey=join(suite,'two.key');wrongCert=join(suite,'two.pem');
});
after(()=>{if(suite)rmSync(suite,{recursive:true,force:true});});

function run(file:string,args:string[],env:NodeJS.ProcessEnv){
  return new Promise<{code:number|null,stdout:string,stderr:string}>((resolve,reject)=>{
    const c=spawn('bash',[join(kit,file),...args],{env,cwd:project,stdio:['ignore','pipe','pipe'],timeout:25000});
    const out:Buffer[]=[],err:Buffer[]=[];
    c.stdout.on('data',b=>out.push(b));c.stderr.on('data',b=>err.push(b));c.on('error',reject);
    c.on('close',(code,signal)=>{
      if(signal)return reject(Error('Timed out or terminated: '+signal));
      const stdout=Buffer.concat(out).toString(),stderr=Buffer.concat(err).toString();
      assert(!stdout.includes(marker)&&!stderr.includes(marker),'Sensitive fixture output in logs');
      resolve({code,stdout,stderr});
    });
  });
}

async function fixture(fn:(q:ReturnType<typeof setup>)=>Promise<void>){
  const q=setup();
  try{await fn(q);}finally{q.db.close();rmSync(q.dir,{recursive:true,force:true});}
}
function setup(){
  const dir=mkdtempSync(join(suite,'case-'));
  for(const d of ['data','bin','state','remote','restore','scratch','data/icon_cache','data/attachments','data/sends']){
    mkdirSync(join(dir,d),{recursive:true,mode:0o700});
  }
  writeFileSync(join(dir,'QA-ONLY'),'1');
  writeFileSync(join(dir,'rclone.conf'),'# '+marker,{mode:0o600});
  writeFileSync(join(dir,'ops'),'');
  const files=['rsa_key.pem','attachments/attachment','sends/send','config.json','icon_cache/excluded','db_20260101_000000.sqlite3'];
  for(const n of files)writeFileSync(join(dir,'data',n),marker+':'+n);
  const shellQuote=(s:string)=>"'"+s.replaceAll("'","'\\''")+"'";
  for(const [stub,role] of [['docker','docker'],['rclone','rclone'],['fixture-vaultwarden','vaultwarden']]){
    writeFileSync(join(dir,'bin',stub),'#!/bin/sh\nexec env QA_VW_ROOT='+shellQuote(dir)+' '+shellQuote(process.execPath)+' '+shellQuote(fake)+' '+role+' "$@"\n',{mode:0o700});
  }
  const opaque=randomBytes(16*1024);writeFileSync(join(dir,'data/attachments/opaque'),opaque);
  writeFileSync(join(dir,'bin/date'),'#!/bin/sh\nif [ "$*" = "-u +%s" ] && [ -f "$QA_VW_ROOT/clock" ]; then cat "$QA_VW_ROOT/clock"; else exec /bin/date "$@"; fi\n',{mode:0o700});
  const db=new DatabaseSync(join(dir,'data/db.sqlite3'));
  db.exec('PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE users(v TEXT); CREATE TABLE ciphers(v TEXT); CREATE TABLE organizations(v TEXT);');
  db.prepare('INSERT INTO users VALUES(?)').run(marker);
  db.exec('PRAGMA wal_checkpoint(TRUNCATE);');
  // Keep this connection open throughout: one more committed row exists ONLY in the WAL.
  db.prepare('INSERT INTO users VALUES(?)').run(marker);
  db.prepare('INSERT INTO ciphers VALUES(?)').run(marker);
  assert(statSync(join(dir,'data/db.sqlite3-wal')).size>32);
  const baseOnly=join(dir,'checkpoint-only.sqlite');copyFileSync(join(dir,'data/db.sqlite3'),baseOnly);
  const checkpoint=new DatabaseSync(baseOnly,{readOnly:true});
  try{assert.equal(checkpoint.prepare('SELECT count(*) AS n FROM users').get()!.n,1);}
  finally{checkpoint.close();}
  const env={PATH:join(dir,'bin')+':'+process.env.PATH,HOME:dir,TMPDIR:join(dir,'scratch'),QA_VW_ROOT:dir,
    VW_LABEL:'fixture.role=vault',VW_VOLUME:'fixture-volume',VW_STATE_DIR:join(dir,'state'),VW_BUCKET:'fixture-bucket',
    VW_CERT:cert,RCLONE_CONFIG:join(dir,'rclone.conf'),LC_ALL:'C'};
  const backup=(mode='',args:string[]=[])=>run('backup.sh',args,{...env,QA_VW_MODE:mode});
  const drill=(object:string,sha:string,good=true,prepare=false,openssl='openssl')=>run('restore-drill.sh',[object,sha,...(prepare?['--prepare']:[])],{...env,VW_OPENSSL:openssl,VW_RESTORE_PARENT:join(dir,'restore'),VW_CERT:good?cert:wrongCert,VW_KEY:good?key:wrongKey});
  const before=readdirSync(join(dir,'data')).sort();
  const cleanup=()=>{
    assert.deepEqual(readdirSync(join(dir,'data')).sort(),before,'Container staging or source collateral');
    for(const n of files)assert.equal(readFileSync(join(dir,'data',n),'utf8'),marker+':'+n);
    for(const d of ['restore','scratch'])assert.deepEqual(readdirSync(join(dir,d)),[],'Temporary files retained in '+d);
    const state=join(dir,'state');
    function inspectState(path:string){
      for(const n of readdirSync(path)){
        const p=join(path,n),st=lstatSync(p);
        if(path===state&&n==='receipts'&&st.isDirectory()){inspectState(p);continue;}
        assert(st.isFile(),'Unexpected scratch under state');assert.equal(st.mode&0o077,0);
        assert(!readFileSync(p).includes(marker),'Plaintext retained in state');
      }
    }
    inspectState(state);
  };
  const ops=()=>readFileSync(join(dir,'ops'),'utf8').trim().split('\n');
  return {dir,db,backup,drill,cleanup,ops};
}

test('required ShellCheck passes for every backup and restore script',()=>{
  // Required on CI, not an optional skip. No package download, Docker or R2.
  requireSuccess('shellcheck',['--version']);
  requireSuccess('shellcheck',[...['backup.sh','snapshot.sh','restore-drill.sh'].map(v=>join(kit,v))]);
});

test('live WAL → native backup → encrypted recent/monthly → isolated count-only restore',async()=>fixture(async q=>{
  const out=await q.backup();assert.equal(out.code,0,out.stderr);
  const [name]=readdirSync(join(q.dir,'remote/recent'));const object='recent/'+name;
  const encrypted=readFileSync(join(q.dir,'remote',object));assert(!encrypted.includes(marker));const sha=digest(encrypted);
  // Independent member oracle: decrypt only this synthetic fixture. Plaintext stays in test memory.
  const plain=spawnSync('openssl',['cms','-decrypt','-binary','-inform','DER','-recip',cert,'-inkey',key],{input:encrypted});
  assert.equal(plain.status,0,'Cannot decrypt fixture archive');
  const list=spawnSync('tar',['-tzf','-'],{input:plain.stdout});assert.equal(list.status,0);
  assert.deepEqual(list.stdout.toString().trim().split('\n').sort(),['db.sqlite3','rsa_key.pem','attachments/','attachments/attachment','attachments/opaque','sends/','sends/send','config.json'].sort());
  for(const n of ['config.json','rsa_key.pem','attachments/attachment','attachments/opaque','sends/send']){
    const item=spawnSync('tar',['-xOzf','-',n],{input:plain.stdout});
    assert.equal(item.status,0);assert.ok(item.stdout.equals(readFileSync(join(q.dir,'data',n))),'Restored asset mismatch');
  }
  const monthly=readdirSync(join(q.dir,'remote/monthly'));assert.equal(monthly.length,1);
  assert.equal(digest(readFileSync(join(q.dir,'remote/monthly',monthly[0]))),sha);
  const restored=await q.drill(object,sha);assert.equal(restored.code,0,restored.stderr);
  assert.match(restored.stdout,/users=2\b/);assert.match(restored.stdout,/ciphers=1\b/);assert.match(restored.stdout,/organizations=0\b/);
  assert(!restored.stdout.includes(name));q.cleanup();
  const second=await q.backup();assert.equal(second.code,0,second.stderr);q.cleanup();
  assert.equal(readdirSync(join(q.dir,'remote/recent')).length,2,'Two unique recent objects');
  assert.equal(q.ops().filter(s=>s.startsWith('upload monthly/')).length,1,'One immutable monthly object');
}));

test('wrong private key, incorrect receipt and changed authenticated ciphertext are refused',async()=>fixture(async q=>{
  const out=await q.backup();assert.equal(out.code,0,out.stderr);
  const object='recent/'+readdirSync(join(q.dir,'remote/recent'))[0],p=join(q.dir,'remote',object),b=readFileSync(p),orig=digest(b);
  assert.notEqual((await q.drill(object,orig,false)).code,0);q.cleanup();
  // 16 KiB incompressible synthetic attachment: the midpoint is ciphertext, not a CMS framing byte.
  assert(b.length>16000);b[Math.floor(b.length/2)]^=1;writeFileSync(p,b);
  for(const sha of [orig,digest(b)]){
    const r=await q.drill(object,sha);assert.notEqual(r.code,0);assert(!r.stdout.includes('users='));
    q.cleanup();
  }
}));

test('zero or multiple matching containers and changed mount fail before reading',async()=>fixture(async q=>{
  for(const mode of ['zero','many','volume-mismatch']){
    const r=await q.backup(mode);assert.notEqual(r.code,0);q.cleanup();
    assert(!q.ops().includes('exec')&&!q.ops().includes('snapshot'));assert.equal(readdirSync(join(q.dir,'remote')).length,0);
  }
}));

test('native snapshot failure removes its own outputs and does not upload',async()=>fixture(async q=>{
  const r=await q.backup('snapshot-fail');assert.notEqual(r.code,0);q.cleanup();
  assert(q.ops().includes('snapshot'));assert.equal(readdirSync(join(q.dir,'remote')).length,0);
}));

test('mid-upload and checksum failures preserve the previous successful receipt',async()=>fixture(async q=>{
  const ok=await q.backup();assert.equal(ok.code,0,ok.stderr);
  const object='recent/'+readdirSync(join(q.dir,'remote/recent'))[0],p=join(q.dir,'remote',object),sha=digest(readFileSync(p));
  const previous=readFileSync(join(q.dir,'state/status'),'utf8');
  for(const mode of ['half-upload','corrupt-upload','corrupt-metadata']){
    const r=await q.backup(mode);assert.notEqual(r.code,0);q.cleanup();assert.equal(digest(readFileSync(p)),sha);
    const receipt=readFileSync(join(q.dir,'state/receipts',object.slice(7)+'.txt'),'utf8');
    assert(receipt.includes(sha),'Last successful digest must survive a subsequent failure');
    assert.equal(readFileSync(join(q.dir,'state/status'),'utf8'),previous.replace('result=ok','result=failed'));
  }
}));

test('two concurrent backups cannot both enter the container or publish',async()=>fixture(async q=>{
  const first=q.backup('slow-upload');
  try{
    for(let i=0;i<160&&!existsSync(join(q.dir,'uploading'));i++)await delay(40);
    assert(existsSync(join(q.dir,'uploading')),'First writer never reached controlled upload');
    const ops=q.ops().length;
    const second=await q.backup();assert.notEqual(second.code,0);assert.equal(q.ops().length,ops);
  }finally{writeFileSync(join(q.dir,'release-upload'),'1');const r=await first;assert.equal(r.code,0,r.stderr);}
  q.cleanup();assert.equal(q.ops().filter(s=>s==='snapshot').length,1);
}));

test('persistent timer checks one global 72-hour slot across a month and catches up only once',async()=>fixture(async q=>{
  const timer=readFileSync(join(kit,'infra-vault-backup.timer'),'utf8');
  assert.match(timer,/^OnCalendar=\*-\*-\* 03:00:00 UTC$/m);assert.match(timer,/^Persistent=true$/m);
  const anchor=10800,span=3*86400;
  const endJan=Date.UTC(2026,0,31,3)/1000;
  const t=anchor+Math.floor((endJan-anchor)/span)*span;
  const at=async (time:number)=>{
    writeFileSync(join(q.dir,'clock'),String(time));
    const r=await q.backup('',['--scheduled']);assert.equal(r.code,0,r.stdout);
    return q.ops().filter(line=>line==='snapshot').length;
  };
  assert.equal(await at(t),1);assert.equal(await at(t+86400),1);assert.equal(await at(t+2*86400),1);
  assert.equal(await at(t+span),2);assert.equal(readdirSync(join(q.dir,'remote/monthly')).length,2);
  assert.equal(await at(t+span*4+7200),3);assert.equal(await at(t+span*4+7201),3);
  q.cleanup();
}));

test('monthly upload with a lost acknowledgment resumes by verifying the existing object, never re-uploading',async()=>fixture(async q=>{
  const failed=await q.backup('monthly-lost-ack');assert.notEqual(failed.code,0);
  const monthly=readdirSync(join(q.dir,'remote/monthly'));assert.equal(monthly.length,1);
  const object='monthly/'+monthly[0],original=digest(readFileSync(join(q.dir,'remote',object)));
  const fixed=await q.backup();assert.equal(fixed.code,0,fixed.stdout);
  assert.equal(q.ops().filter(line=>line==='upload '+object).length,1);assert(q.ops().includes('download '+object));
  assert.equal(digest(readFileSync(join(q.dir,'remote',object))),original);q.cleanup();
}));

test('scheduled backup retries next daily tick until verified; only success consumes the UTC slot',async()=>fixture(async q=>{
  const anchor=10800,span=259200,start=anchor+Math.floor((Date.UTC(2026,0,31,3)/1000-anchor)/span)*span;
  const clock=(day:number)=>writeFileSync(join(q.dir,'clock'),String(start+day*86400));
  clock(0);const failed=await q.backup('snapshot-fail',['--scheduled']);assert.notEqual(failed.code,0);
  const status=()=>readFileSync(join(q.dir,'state/status'),'utf8');
  assert.match(status(),/^last_success_unix=0\nresult=failed\n/);
  clock(1);const retry=await q.backup('',['--scheduled']);assert.equal(retry.code,0,retry.stdout);
  const success=status();assert.match(success,new RegExp('^last_success_unix='+(start+86400)+'\nresult=ok\n'));
  const ops=q.ops();
  clock(2);const skip=await q.backup('',['--scheduled']);assert.equal(skip.code,0);
  assert.equal(status(),success);assert.deepEqual(q.ops(),ops,'No container access on day three');
  clock(3);const next=await q.backup('',['--scheduled']);assert.equal(next.code,0,next.stdout);
  assert.equal(q.ops().filter(line=>line==='snapshot').length,3);q.cleanup();
}));

test('version banner is informational; successful backup must produce one new SQLite snapshot',async()=>fixture(async q=>{
  for(const [mode,version] of [['version-alternate','1.38.2'],['version-untrusted','unknown']]){
    assert.equal((await q.backup(mode)).code,0);
    assert(readFileSync(join(q.dir,'state/status'),'utf8').endsWith('vaultwarden_version='+version+'\n'));q.cleanup();
  }
  const uploads=q.ops().filter(op=>op.startsWith('upload '));
  for(const mode of ['snapshot-no-output','snapshot-bad-header','snapshot-extra-file']){
    assert.notEqual((await q.backup(mode)).code,0);q.cleanup();
    assert.deepEqual(q.ops().filter(op=>op.startsWith('upload ')),uploads);
  }
}));

test('LibreSSL or missing OpenSSL 3 fails clearly before any R2 access or key use',async()=>fixture(async q=>{
  const libressl=join(q.dir,'bin','libressl');
  writeFileSync(libressl,'#!/bin/sh\nprintf "LibreSSL 3.3.6\\n"\n',{mode:0o700});
  for(const bin of [libressl,join(q.dir,'bin','not-installed')]){
    const r=await q.drill('monthly/2026-01.cms','0'.repeat(64),true,false,bin);
    assert.notEqual(r.code,0);assert.match(r.stderr,/requires OpenSSL 3; set VW_OPENSSL/);
    assert(!q.ops().some(op=>op.startsWith('download ')));q.cleanup();
  }
}));

test('minimal vault restores into a new dedicated directory; preparing twice cannot overwrite it',async()=>fixture(async q=>{
  const optional=['attachments','sends','config.json'];
  for(const n of optional)renameSync(join(q.dir,'data',n),join(q.dir,'absent-'+n));
  try{
    const ok=await q.backup();assert.equal(ok.code,0,ok.stdout);
    const name=readdirSync(join(q.dir,'remote/recent'))[0],object='recent/'+name,sha=digest(readFileSync(join(q.dir,'remote',object)));
    const one=await q.drill(object,sha,true,true);assert.equal(one.code,0,one.stdout);
    const prepared=join(q.dir,'restore/verified-restore'),data=join(prepared,'data');
    assert.deepEqual(readdirSync(data).sort(),['db.sqlite3','rsa_key.pem']);
    writeFileSync(join(data,'owner-sentinel'),'preserve');
    const again=await q.drill(object,sha,true,true);assert.notEqual(again.code,0);
    assert.deepEqual(readdirSync(join(q.dir,'restore')),['verified-restore']);
    assert.equal(readFileSync(join(data,'owner-sentinel'),'utf8'),'preserve');
    assert.equal(readFileSync(join(data,'rsa_key.pem'),'utf8'),marker+':rsa_key.pem');
    rmSync(prepared,{recursive:true});
  }finally{
    for(const n of optional)renameSync(join(q.dir,'absent-'+n),join(q.dir,'data',n));
  }
  q.cleanup();
}));

test('journal recovery refuses a wrong marker and cleans only the matching interrupted snapshot',async()=>fixture(async q=>{
  const failed=await q.backup('snapshot-fail');assert.notEqual(failed.code,0);
  const data=join(q.dir,'data'),intent=join(q.dir,'state/snapshot.intent');
  const [,nonce,owner]=readFileSync(intent,'utf8').trim().split(' ');
  assert.match(nonce,/^[a-f0-9]{32}$/);assert.match(owner,/^[a-f0-9]{32}$/);
  const orphan=join(data,'.infra-vw-'+nonce),other=join(data,'.infra-vw-untouched');
  mkdirSync(orphan,{mode:0o700});mkdirSync(other,{mode:0o700});
  writeFileSync(join(orphan,'db.sqlite3'),marker);writeFileSync(join(other,'keep'),marker);
  try{
    writeFileSync(join(orphan,'.owner'),'unrelated\n');
    const refused=await q.backup();assert.notEqual(refused.code,0);
    assert.equal(readFileSync(join(orphan,'db.sqlite3'),'utf8'),marker);assert(existsSync(intent));
    writeFileSync(join(orphan,'.owner'),owner+'\n');
    // flock on this open directory description is retained until the parent closes it.
    const fd=openSync(orphan,'r');
    try{
      const lock=spawnSync('flock',['-nx','3'],{stdio:['ignore','ignore','ignore',fd]});assert.equal(lock.status,0);
      const busy=await q.backup();assert.notEqual(busy.code,0);assert(existsSync(orphan)&&existsSync(intent));
    }finally{closeSync(fd);}
    const cleaned=await q.backup();assert.equal(cleaned.code,0,cleaned.stdout);
    assert(!existsSync(orphan)&&!existsSync(intent));assert.equal(readFileSync(join(other,'keep'),'utf8'),marker);
    assert.equal(q.ops().filter(line=>line==='recover').length,3);
  }finally{rmSync(other,{recursive:true,force:true});}
  q.cleanup();
}));
