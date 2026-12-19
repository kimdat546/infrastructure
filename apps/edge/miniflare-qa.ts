// Explicit offline QA runner only. Not imported by deployed entry points.
import {createHash} from 'node:crypto';
import {accessSync,constants,readFileSync,realpathSync,statSync} from 'node:fs';
import {createRequire} from 'node:module';
import {isAbsolute,join,sep} from 'node:path';

function object(value:unknown):Record<string,unknown> {
  if (!value || typeof value!=='object' || Array.isArray(value)) throw Error('invalid runner manifest or lock');
  return value as Record<string,unknown>;
}
function directMiniflare(value:unknown):string {
  const manifest=object(value);
  const names=['dependencies','devDependencies','optionalDependencies','peerDependencies'];
  const specs=names.map(name=>manifest[name]===undefined?undefined:object(manifest[name]).miniflare)
    .filter(value=>value!==undefined);
  if (specs.length!==1 || typeof specs[0]!=='string') throw Error('runner must directly depend on Miniflare');
  return specs[0];
}
function hasHttpsTarball(value:unknown):boolean {
  if (typeof value!=='string' || value!==value.trim()) return false;
  try {
    const url=new URL(value);
    return url.protocol==='https:' && url.hostname!=='' && url.pathname.endsWith('.tgz') &&
      !url.username && !url.password && !url.search && !url.hash;
  } catch { return false; }
}
function pin(value:unknown,version:RegExp,name:string):string {
  const entry=object(value);
  if (entry.link===true || typeof entry.version!=='string' || !version.test(entry.version) ||
      !hasHttpsTarball(entry.resolved) ||
      typeof entry.integrity!=='string' || !/^sha512-[A-Za-z0-9+/]{86}==$/.test(entry.integrity))
    throw Error('runner lock must pin an exact version, HTTPS tarball and integrity for '+name);
  return entry.version;
}
export function lockedVersions(manifest:unknown,lock:unknown) {
  const file=object(lock);
  const packages=object(file.packages);
  if ((file.lockfileVersion!==2 && file.lockfileVersion!==3) || directMiniflare(manifest)!==directMiniflare(packages['']))
    throw Error('runner manifest and package-lock must agree');
  return {
    miniflare:pin(packages['node_modules/miniflare'],/^3\.\d+\.\d+$/,'Miniflare 3'),
    workerd:pin(packages['node_modules/workerd'],/^1\.\d+\.\d+$/,'workerd')
  };
}

function openRunner() {
  if (process.env.MINIFLARE_WORKERD_PATH!==undefined)
    throw Error('unset MINIFLARE_WORKERD_PATH to use the locked local binary');
  const dir=process.env.INFRA_EDGE_QA_RUNNER;
  if (!dir || !isAbsolute(dir)) throw Error('set INFRA_EDGE_QA_RUNNER to the absolute prepared runner directory');
  const root=realpathSync(dir);
  const manifest=readFileSync(join(root,'package.json'),'utf8');
  const lock=readFileSync(join(root,'package-lock.json'));
  const lockFile=JSON.parse(lock.toString('utf8'));
  const versions=lockedVersions(JSON.parse(manifest),lockFile);
  const platformPackages:Record<string,string>={
    'darwin:arm64':'@cloudflare/workerd-darwin-arm64','darwin:x64':'@cloudflare/workerd-darwin-64',
    'linux:arm64':'@cloudflare/workerd-linux-arm64','linux:x64':'@cloudflare/workerd-linux-64'
  };
  const nativeName=platformPackages[process.platform+':'+process.arch];
  if (!nativeName) throw Error('the locked QA runner requires macOS or Linux, arm64 or x64');
  const native=pin(object(lockFile.packages)['node_modules/'+nativeName],/^1\.\d+\.\d+$/,'platform workerd');
  if (native!==versions.workerd) throw Error('workerd and its platform binary lock versions differ');
  const require=createRequire(join(root,'package.json'));
  const packageDir=(name:string,version:string)=>{
    const path=join(root,'node_modules',name);
    const installed=object(JSON.parse(readFileSync(join(path,'package.json'),'utf8')));
    if (realpathSync(path)!==path || installed.name!==name || installed.version!==version)
      throw Error('installed QA package differs from the reviewed lock: '+name);
    return path;
  };
  const miniflareDir=packageDir('miniflare',versions.miniflare);
  const workerdDir=packageDir('workerd',versions.workerd);
  const nativeDir=packageDir(nativeName,native);
  const binary=realpathSync(join(nativeDir,'bin','workerd'));
  if (!binary.startsWith(nativeDir+sep) || !statSync(binary).isFile())
    throw Error('the locked workerd binary is not a regular local file');
  accessSync(binary,constants.X_OK);
  const entry=realpathSync(require.resolve('miniflare'));
  if (!entry.startsWith(miniflareDir+sep) ||
      !realpathSync(createRequire(entry).resolve('workerd')).startsWith(workerdDir+sep))
    throw Error('QA module resolution escapes the locked runner');
  return {entry,require,versions,lockSha256:createHash('sha256').update(lock).digest('hex')};
}

export function loadMiniflare() {
  const runner=openRunner();
  const {Miniflare,Response}=runner.require(runner.entry);
  if (typeof Miniflare!=='function') throw Error('locked Miniflare does not expose its v3 constructor');
  // Miniflare's own Response class: required for values passed into Worker APIs such as caches.
  return {Miniflare,Response:Response as typeof globalThis.Response,versions:runner.versions,lockSha256:runner.lockSha256};
}
if (import.meta.main) {
  try {
    const {versions,lockSha256}=loadMiniflare();
    console.log('Offline QA runner: Miniflare %s, workerd %s, lock SHA-256 %s',
      versions.miniflare,versions.workerd,lockSha256);
  } catch (error) {
    const message=error instanceof Error && error.name==='Error' && !('code' in error)
      ? error.message : 'cannot resolve the prepared runner';
    console.error('Offline edge QA blocker: '+message+'. See runbooks/PRIVATE_DASHBOARD.md#reproduce-locally.');
    process.exitCode=1;
  }
}
