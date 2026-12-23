const DAY=86400;
export type StorageDay=[number,number,number,number];
export const storageReasons={
  denied:'Cloudflare denied this read.',
  incomplete_days:'A complete day is missing from D1 or R2 analytics.',
  invalid_response:'Cloudflare returned invalid or ambiguous storage data.',
  unavailable:'The storage analytics read did not complete.',
  token_missing:'The read token is not configured.'
} as const;
export type StorageReason=keyof typeof storageReasons;
export type StorageView={status:'observed';days:StorageDay[]}|{status:'unknown';reason:StorageReason};

export function decodeStorage(input:unknown,now:number):StorageView {
  if(!input||typeof input!=='object')throw Error('Invalid storage evidence');
  const v=input as Record<string,unknown>;
  if(v.status==='unknown'&&typeof v.reason==='string'&&Object.hasOwn(storageReasons,v.reason))
    return {status:'unknown',reason:v.reason as StorageReason};
  const rows=v.days,midnight=now-now%DAY;
  if(v.status!=='observed'||!Array.isArray(rows)||rows.length!==7||
    !rows.every((d,i)=>Array.isArray(d)&&d.length===4&&d[0]===midnight-(7-i)*DAY&&
      d.every(n=>Number.isSafeInteger(n)&&n>=0&&n<=1e14)))throw Error('Invalid storage evidence');
  return {status:'observed',days:rows as StorageDay[]};
}
