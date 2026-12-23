const regional=new Intl.DateTimeFormat('en-GB',{timeZone:'Asia/Ho_Chi_Minh',year:'numeric',month:'short',day:'2-digit',hour:'2-digit',minute:'2-digit',hourCycle:'h23'});
export const ict=(seconds:number)=>regional.format(seconds*1000)+' ICT';
export function age(seconds:number,now:number){
  const diff=Math.floor(now-seconds);
  if(diff<0)return 'ahead of clock';
  if(diff<60)return diff+'s ago';
  if(diff<3600)return Math.floor(diff/60)+'m ago';
  if(diff<86400)return Math.floor(diff/3600)+'h ago';
  return Math.floor(diff/86400)+'d ago';
}
