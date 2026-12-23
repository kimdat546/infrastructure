import {parseSample,type Sample} from './machine';
export type Observation=[number,number|null,number|null];
export function observations(input:unknown,now:number):Observation[]{
  if(!Array.isArray(input)||input.length>8)throw Error('Invalid history');
  let previous=now+1;
  for(const row of input){
    if(!Array.isArray(row)||row.length!==3||!Number.isSafeInteger(row[0])||
       row[0]<1700000000||row[0]>=previous||
       !row.slice(1).every(n=>n===null||(Number.isSafeInteger(n)&&n>=0&&n<=2147483647))||
       (row[1]===null)!==(row[2]===null)||row[2]>row[1])throw Error('Invalid reading');
    previous=row[0];
  }
  return input as Observation[];
}
export function devices(input:unknown,now:number):Sample[]|null{
  if(input===null)return null;
  if(!Array.isArray(input)||input.length>3)throw Error('Invalid devices');
  const samples=input.map(x=>parseSample(JSON.stringify(x),now));
  if(new Set(samples.map(x=>x.node)).size!==samples.length)throw Error('Duplicate device');
  return samples;
}
export async function extra(path:'audit'|'machines'|'activity'|'storage',signal:AbortSignal):Promise<unknown>{
  const r=await fetch('/api/v1/'+path,{credentials:'same-origin',cache:'no-store',redirect:'error',signal});
  if(!r.ok||r.headers.get('content-type')?.split(';')[0]!=='application/json')throw Error('Unavailable');
  const raw=await r.text();
  if(raw.length>8192)throw Error('Too large');
  return JSON.parse(raw);
}
