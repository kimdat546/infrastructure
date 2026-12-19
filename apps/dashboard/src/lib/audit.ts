// Allow only structured facts. No remote messages, paths, credentials or raw output.
export const reasons={
  installed:'The new binary passed its local sample check.',
  unhealthy:'The candidate failed its sample check. The active version was kept.',
  recovered:'The running binary failed. The previous version passed its check.',
  unavailable:'No healthy local sample was available.',
  interrupted:'An earlier check stopped before activation. The old version was kept.',
  manifest:'The release could not be authenticated. Check the key, target and expiry.',
  download:'The release download failed. Check connectivity and release availability.',
  digest:'The artifact did not match the signed SHA-256 digest.',
  delivery:'The sample was not acknowledged. Check the endpoint, clock and enrollment.',
  accepted:'The receiver acknowledged the signed sample.',
  check:'The release endpoint did not respond as expected.'
};
export type Audit={node:'thinkpad-e480'|'vps'|'mac';trace:string;observed:number;sent:number;
 action:'update'|'rollback'|'sample';code:keyof typeof reasons;version:number;target:number;elapsed_ms:number};
export function audit(input:unknown,now:number):Audit{
  const a=input as Audit;
  if(!a || Object.keys(a).sort().join(',')!=='action,code,elapsed_ms,node,observed,sent,target,trace,version' ||
    !['thinkpad-e480','vps','mac'].includes(a.node)||typeof a.trace!=='string'||!/^[a-f0-9]{32}$/.test(a.trace)||
    typeof a.code!=='string'||!Object.hasOwn(reasons,a.code)||
    a.action!==(['accepted','delivery','unavailable'].includes(a.code)?'sample':a.code==='recovered'?'rollback':'update')||
    ![a.observed,a.sent,a.target,a.version,a.elapsed_ms].every(n=>Number.isSafeInteger(n)&&n>=0&&n<=4294967295)||
    a.elapsed_ms>180000||a.observed<1700000000||a.observed>a.sent||a.sent>now+60||a.sent-a.observed>604800)throw Error('Invalid event');
  return a;
}
