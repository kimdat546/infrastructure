// Offline test double for docker, the 1.37.1 backup subcommand and rclone; never talks to a daemon or network.
import {appendFileSync,copyFileSync,existsSync,mkdirSync,readFileSync,writeFileSync} from 'node:fs';
import {basename,dirname,isAbsolute,join,resolve,sep} from 'node:path';
import {spawnSync} from 'node:child_process';
import {DatabaseSync} from 'node:sqlite';

const [role,...args]=process.argv.slice(2),root=process.env.QA_VW_ROOT!;
if(!root||!existsSync(join(root,'QA-ONLY')))throw Error('Fixture is not initialized');
const mode=process.env.QA_VW_MODE||'',id='1'.repeat(64),volume='fixture-volume';
const log=(op:string)=>appendFileSync(join(root,'ops'),op+'\n');
const fail=()=>{process.stderr.write('PRIVATE-QA-MARKER\n');process.exit(29);};
if(role==='docker'){
  if(args[0]==='ps'){
    if(!args.includes('label=fixture.role=vault')||!args.includes('volume='+volume))throw Error('Selection must be explicit');
    log('ps');if(mode!=='zero')console.log(id);
    if(mode==='many')console.log('2'.repeat(64));
  }else if(args[0]==='inspect'&&args.includes(id)){
    log('inspect');console.log(mode==='volume-mismatch'?'volume:other':'volume:'+volume);
  }else if(args.join(' ')==='exec '+id+' /vaultwarden --version'){
    console.log(mode==='version-alternate'?'Vaultwarden 1.38.2':mode==='version-untrusted'?'PRIVATE-QA-MARKER':'Vaultwarden 1.37.1');
  }else if(args[0]==='exec'&&args.includes(id)&&args.includes('/data')&&args.includes('/vaultwarden')){
    log(args.includes('recover')?'recover':'exec');writeFileSync(join(root,'native-mode'),mode);
    const idx=args.indexOf('/bin/sh');
    if(idx<0)throw Error('Unexpected container command');
    const argv=args.slice(idx+1).map(v=>v==='/data'?join(root,'data'):v==='/vaultwarden'?join(root,'bin','fixture-vaultwarden'):v);
    const child=spawnSync('/bin/sh',argv,{stdio:'inherit'});
    process.exit(child.status??1);
  }else throw Error('Unexpected docker operation');
}else if(role==='vaultwarden'){
  if(args.join(' ')==='--version')console.log('Vaultwarden 1.37.1');
  else if(args.join(' ')==='backup'){
    log('snapshot');
    const link=process.env.DATABASE_URL!;
    if(!link||!resolve(link).startsWith(join(root,'data')+sep))throw Error('Backup must be scoped to fixture');
    const nativeMode=readFileSync(join(root,'native-mode'),'utf8');
    const dest=join(dirname(link),'db_20260102_030405.sqlite3');
    if(nativeMode==='snapshot-no-output')process.exit(0);
    if(nativeMode==='snapshot-bad-header'){writeFileSync(dest,'SQLite format 3!');process.exit(0);}
    if(nativeMode==='snapshot-extra-file')writeFileSync(join(dirname(link),'.unexpected'),'ignored?');
    const db=new DatabaseSync(link,{readOnly:true});try{db.prepare('VACUUM INTO ?').run(dest);}finally{db.close();}
    if(readFileSync(join(root,'native-mode'),'utf8')==='snapshot-fail')fail();
    console.log("Backup to '"+dest+"' was successful");
  }else throw Error('Unexpected Vaultwarden operation');
}else if(role==='rclone'){
  const command=args.find(a=>['lsf','copyto','cat','size','check','lsjson'].includes(a));
  const remotes=args.filter(a=>a.startsWith('r2vault:'));
  if(!command||remotes.length!==1)throw Error('Unexpected rclone operation');
  const bucket='r2vault:fixture-bucket';
  const key=remotes[0].slice(bucket.length).replace(/^\//,'');
  if((remotes[0]!==bucket&&!remotes[0].startsWith(bucket+'/'))||key.includes('..'))throw Error('Wrong scope');
  const path=join(root,'remote',key);
  const meta=join(root,'object-meta',key+'.json');
  if(command==='lsjson'){
    if(!args.includes('--stat')||!args.includes('--metadata'))throw Error('Only stat with metadata is supported');
    log('metadata '+key);
    const body=readFileSync(path),metadata=JSON.parse(readFileSync(meta,'utf8'));
    const status={Path:basename(key),Name:basename(key),Size:body.length,MimeType:'application/octet-stream',ModTime:'2026-01-01T00:00:00Z',IsDir:false,Metadata:metadata};
    console.log(JSON.stringify(status,null,'	'));
  }else if(command==='lsf'){
    log('lsf');
    const pattern=args[args.indexOf('--include')+1];
    if(key!==''||!args.includes('--include')||!/^\/monthly\/\d{4}-\d{2}\.cms$/.test(pattern))throw Error('Unexpected list scope');
    if(existsSync(join(path,pattern.slice(1))))console.log(pattern.slice(1));
  }else if(command==='copyto'){
    const index=args.indexOf(remotes[0]);
    const other=args[index-1]&&isAbsolute(args[index-1])?args[index-1]:args[index+1];
    if(!other||!isAbsolute(other)||!resolve(other).startsWith(root+sep))throw Error('Wrong local copy path');
    if(index>0&&args[index-1]===other){
      log('upload '+key);mkdirSync(dirname(path),{recursive:true});
      if(existsSync(path))throw Error('Would overwrite a locked object');
      const bytes=readFileSync(other);
      if(mode==='slow-upload'){
        writeFileSync(join(root,'uploading'),'1');
        for(let i=0;!existsSync(join(root,'release-upload'))&&i<200;i++)Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,25);
      }
      if(mode==='half-upload'){
        writeFileSync(path,bytes.subarray(0,Math.floor(bytes.length/2)));fail();
      }
      if(mode==='corrupt-upload')bytes[bytes.length-1]^=1;
      const tag=args[args.indexOf('--metadata-set')+1];
      if(!args.includes('--metadata-set')||!/^vw-ciphertext-sha256=[0-9a-f]{64}$/.test(tag))throw Error('Expected ciphertext digest metadata');
      mkdirSync(dirname(meta),{recursive:true});
      writeFileSync(meta,JSON.stringify({'vw-ciphertext-sha256':mode==='corrupt-metadata'?'0'.repeat(64):tag.split('=')[1]}));
      writeFileSync(path,bytes);
      if(mode==='monthly-lost-ack'&&key.startsWith('monthly/'))fail();
    }else {log('download '+key);copyFileSync(path,other);}
  }else throw Error('Unexpected rclone operation '+command);
}else throw Error('Unknown fixture command');
