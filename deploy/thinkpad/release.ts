// Node 24, trusted offline signing machine only. Private keys never go to the Worker.
import {generateKeyPairSync,createPrivateKey,createPublicKey,sign,createHash} from 'node:crypto';
import {readFileSync,writeFileSync,lstatSync} from 'node:fs';
import assert from 'node:assert/strict';
const [mode,path,id,artifact]=process.argv.slice(2);
if(mode==='init'&&path&&!id){
  const {privateKey}=generateKeyPairSync('ed25519');
  writeFileSync(path,privateKey.export({type:'pkcs8',format:'pem'}),{flag:'wx',mode:0o600});
}
assert.ok(['init','public','sign'].includes(mode));
const stat=lstatSync(path);
assert.ok(stat.isFile()&&(stat.mode&0o077)===0);
const key=createPrivateKey(readFileSync(path));
assert.equal(key.asymmetricKeyType,'ed25519');
if(mode==='sign'){
  assert.ok(/^[1-9][0-9]{0,9}$/.test(id)&&Number(id)<=4294967295);
  const file=lstatSync(artifact);
  assert.ok(file.isFile()&&file.size>0&&file.size<=8388608);
  const bytes=readFileSync(artifact);
  assert.ok(bytes.subarray(0,6).equals(Buffer.from([127,69,76,70,2,1]))&&bytes.readUInt16LE(18)===62);
  const hash=createHash('sha256').update(bytes).digest('hex');
  const body=['infra-v1','thinkpad-e480',id,Math.floor(Date.now()/1000)+7*86400,hash].join(' ');
  console.log(body+' '+sign(null,Buffer.from(body),key).toString('hex'));
}else{
  console.log(Buffer.from(createPublicKey(key).export({format:'jwk'}).x!,'base64url').toString('hex'));
}
