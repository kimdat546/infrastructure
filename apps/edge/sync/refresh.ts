// Connector transport for a single operator-initiated refresh. Never ship with the Worker.
// Clients are injected by the authenticated host. No tokens or shell in this module.
type Dict=Record<string,any>;
type Call=(name:string,args:Dict)=>Promise<Dict>;
type Request=(args:Dict)=>Promise<Dict>;
type WindowQueries={today:string;history:string};
type Aggregate={counts:number[];traffic:number[];rows:unknown[]};
type Sample={inventory:number[];rows:unknown[]};
type RecordData={inventory:number[];days:number[][]};
type Bridge={
  owner:string;team:string;call:Call;
  cloud:(observed:number)=>Promise<Aggregate>;
  // Rust prepare-observation plus check-inventory.ts. Neither receives identities.
  validate:(sample:Sample)=>Promise<RecordData>;
  append?:(record:RecordData)=>Promise<{inserted:boolean;matched:boolean}>;
};

// Run this function inside the scoped Cloudflare connection. No raw account data leaves it.
export async function collectCloud(request:Request,account:string,t:number,queries:WindowQueries):Promise<Aggregate>{
  const base='/accounts/'+account;
  const counts:number[]=[];
  const paths=['workers/scripts','pages/projects','d1/database','r2/buckets','/zones','access/apps','cfd_tunnel','subscriptions'];
  for(const name of paths){
    const query=name==='cfd_tunnel'?{is_deleted:false}:name==='/zones'?{'account.id':account}:{};
    const res=await request({method:'GET',path:name==='/zones'?name:base+'/'+name,query});
    const rows=res.result?.buckets??res.result;
    const info=res.result_info;
    const id=name==='d1/database'?'uuid':name==='r2/buckets'?'name':'id';
    if(!res.success || !Array.isArray(rows) || rows.length>=100 || info?.cursor ||
       info?.next_page || (info?.page??1)!==1 || (info?.total_pages??1)>1 ||
       (info?.total_count??rows.length)!==rows.length ||
       (info?.count??rows.length)!==rows.length ||
       (info?.total_count==null && info?.per_page && rows.length>=info.per_page) ||
       rows.some(x=>!x?.[id]) || new Set(rows.map(x=>x[id])).size!==rows.length)
      throw Error('Incomplete Cloudflare collection: '+name);
    if((name==='/zones' && rows.some(x=>x.account?.id!==account)) ||
       (name==='workers/scripts' && !rows.some(x=>x.id==='infra-dashboard')) ||
       (name==='d1/database' && !rows.some(x=>x.name==='infra-dashboard-history')))
      throw Error('Wrong Cloudflare scope');
    counts.push(rows.length);
  }
  for(const name of ['billing/usage','billing/credits']){
    try{
      const res=await request({method:'GET',path:base+'/'+name});
      counts.push(res.success?1:res.status===403?0:-1);
    }catch(error){counts.push(/\b403\b/.test(String(error))?0:-1);}
  }
  const utc=(s:number)=>new Date(s*1000).toISOString().slice(0,19)+'Z';
  const graph=async(query:string,from:number,to:number)=>{
    const res=await request({method:'POST',path:'/graphql',body:{query,variables:{accountTag:account,start:utc(from),end:utc(to)}}});
    const a=res.data?.viewer?.accounts;
    if(res.errors?.length || a?.length!==1 || a[0].accountTag!==account) throw Error('Analytics scope');
    return a[0];
  };
  const midnight=t-t%86400;
  const today=await graph(queries.today,midnight,t-t%60);
  const history=await graph(queries.history,midnight-30*86400,midnight);
  const traffic:number[]=[];
  for(const group of [today.day,today.dashboard]){
    if(!Array.isArray(group)||group.length!==1) throw Error('Analytics missing');
    const s=group[0].sum;
    traffic.push(s.requests,s.errors,s.subrequests);
  }
  if(!Array.isArray(history.days)||history.days.length!==30) throw Error('Incomplete history');
  const rows=history.days.map((r:Dict)=>({dimensions:{date:r.dimensions.date},
    sum:{requests:r.sum.requests,errors:r.sum.errors,subrequests:r.sum.subrequests}}));
  return {counts,traffic,rows};
}

export async function refresh(host:Bridge){
  const clock=()=>Math.floor(Date.now()/1000);
  const observed=clock();
  if(observed%86400<60) throw Error('No complete UTC minute');
  const repos=async()=>{
    const seen=new Set<string>();
    let publicCount=0,privateCount=0,archived=0,project=false;
    for(let page=0;page<12;page++){
      const response=await host.call('github_list_repositories_by_affiliation',
        {affiliation:'owner',page_offset:page,page_size:100});
      const items=response.repositories;
      if(!Array.isArray(items)||items.length>100) throw Error('Repository page');
      for(const r of items){
        if(!r.id || seen.has(r.id) || r.owner?.login!==host.owner ||
           typeof r.archived!=='boolean' || !['public','private'].includes(r.visibility))
          throw Error('Repository scope');
        seen.add(r.id);
        project ||= r.name==='infrastructure';
        if(r.visibility==='public') publicCount++; else privateCount++;
        if(r.archived) archived++;
      }
      if(items.length<100 && project) return [publicCount,privateCount,archived];
      if(items.length<100) break;
    }
    throw Error('Incomplete repository set');
  };
  const deployments=async()=>{
    const teamId=host.team;
    const r=(await host.call('vercel_list_projects',{teamId,limit:'100'})).result;
    const list=r.projects;
    if(!teamId || !Array.isArray(list) || list.length>=100 || r.pagination?.next ||
       list.some(x=>!x.id||!x.name||x.accountId!==teamId) || new Set(list.map(x=>x.id)).size!==list.length)
      throw Error('Project scope');
    let ready=0,failed=0,missing=0;
    for(const p of list){
      const builds=(await host.call('vercel_list_deployments',
        {teamId,projectId:p.id,target:'production',limit:1})).result.deployments.deployments;
      if(!Array.isArray(builds) || builds.length>1 ||
         builds.some(x=>x.name!==p.name||x.target!=='production'||!x.state)) throw Error('Deployment scope');
      if(!builds.length) missing++;
      else if(builds[0].state==='READY') ready++;
      else if(builds[0].state==='ERROR') failed++;
    }
    const to=new Date(observed*1000).toISOString();
    let billing=-1;
    try{
      const res=await host.call('vercel_list_billing_charges',{teamId,from:to.slice(0,7)+'-01T00:00:00Z',to});
      if(res.result) billing=1;
    }catch(e){if(String(e).includes('costs_not_found')) billing=0;}
    return {projects:[list.length,ready,failed,missing],billing};
  };
  const [cloud,github,vercel]=await Promise.all([host.cloud(observed),repos(),deployments()]);
  if(cloud.counts.length!==10 || cloud.traffic.length!==6 || cloud.rows.length!==30)
    throw Error('Incomplete provider snapshot');
  const inventory=[observed,...cloud.counts.slice(0,7),...github,...vercel.projects,
      ...cloud.counts.slice(7),vercel.billing,...cloud.traffic];
  if(!inventory.every(Number.isSafeInteger)) throw Error('Invalid counts');
  const record=await host.validate({inventory,rows:cloud.rows});
  const now=clock();
  if(record.days.length!==30 || JSON.stringify(record.inventory)!==JSON.stringify(inventory) ||
     now<observed || now-observed>600 || Math.floor(now/86400)!==Math.floor(observed/86400))
    throw Error('Stale or inconsistent record');
  if(!host.append) return {observed,status:'validated'};
  const receipt=await host.append(record);
  if(!receipt.inserted || !receipt.matched) throw Error('Verify latest row before retry');
  return {observed,status:'verified'};
}

// Runs only inside the authenticated Cloudflare host, after the reviewed preflight.
// An ambiguous write is never retried. No arbitrary SQL or user-selected resource.
export async function appendVerified(request:Request,account:string,expectedDatabase:string,record:RecordData,slot?:{start:number;end:number}){
  if(!/^[a-f0-9-]{36}$/.test(expectedDatabase)) throw Error('Database identity');
  const base='/accounts/'+account;
  const path=base+'/d1/database/'+expectedDatabase;
  const db=await request({method:'GET',path});
  const settings=await request({method:'GET',path:base+'/workers/scripts/infra-dashboard/settings'});
  const bindings=settings.result?.bindings?.filter((b:Dict)=>b.name==='HISTORY');
  if(!settings.success || !db.success || db.result?.uuid!==expectedDatabase ||
     db.result?.name!=='infra-dashboard-history' || bindings?.length!==1 ||
     bindings[0].type!=='d1' || bindings[0].id!==expectedDatabase) throw Error('Binding mismatch');
  const query=async(sql:string,params:string[]=[])=>{
    const res=await request({method:'POST',path:path+'/query',body:{sql,params}});
    if(!res.success||res.result?.length!==1||!res.result[0].success) throw Error('D1 query failed');
    return res.result[0];
  };
  const now=Math.floor(Date.now()/1000);
  const t=record.inventory[0];
  if(record.inventory.length!==25 || !record.inventory.every(Number.isSafeInteger) ||
     now<t || now-t>600 || Math.floor(now/86400)!==Math.floor(t/86400) ||
     record.days.length!==30 || !record.days.every((row,i)=>row.length===4 &&
       row[0]===t-t%86400-(30-i)*86400 && row[1]>=row[2] &&
       row.slice(1).every(v=>Number.isSafeInteger(v)&&v>=0&&v<=2147483647)))
    throw Error('Invalid record');
  if(slot && (!Number.isSafeInteger(slot.start) || !Number.isSafeInteger(slot.end) ||
     t<slot.start || now>=slot.end || slot.end-slot.start>3600)) throw Error('Outside the scheduled window');
  const inventory=JSON.stringify(record.inventory);
  const days=JSON.stringify(record.days);
  const params=[String(t),inventory,days];
  const insert='INSERT INTO observations (observed, inventory, days) SELECT ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM observations WHERE observed >= ';
  const write=slot
    ?await query(insert+'?4);',[...params,String(slot.start)])
    :await query(insert+'?1);',params);
  const row=(await query('SELECT observed, inventory, days FROM observations ORDER BY observed DESC LIMIT 1')).results[0];
  return {inserted:write.meta.changes===1,matched:row?.observed===t && row.inventory===inventory && row.days===days};
}

type Host=Pick<Bridge,'owner'|'team'|'call'|'validate'>&{
  queries:WindowQueries;
  // Accept the two reviewed Cloudflare function bodies only, bound to the selected account.
  execute:(source:string)=>Promise<any>;
  database?:string;
  slot?:{start:number;end:number};
};

// Compile to ES2022 (no downlevel helpers). Serialize only reviewed local functions.
// Connector arguments are JSON data. No secrets are read or forwarded between providers.
export function syncOnce(host:Host){
  if(host.slot){
    const {start,end}=host.slot;
    const now=Math.floor(Date.now()/1000);
    if(!Number.isSafeInteger(start) || !Number.isSafeInteger(end) ||
       now<start || now>=end || end-start>3600) throw Error('Outside the scheduled window');
  }
  const cloudCall=(fn:typeof collectCloud|typeof appendVerified,args:unknown[])=>{
    const source='async()=>('+fn.toString()+')(arg=>cloudflare.request(arg),accountId,...'+JSON.stringify(args)+')';
    return host.execute(source);
  };
  return refresh({
    owner:host.owner,team:host.team,call:host.call,validate:host.validate,
    cloud:t=>cloudCall(collectCloud,[t,host.queries]),
    append:host.database===undefined?undefined:record=>cloudCall(appendVerified,[host.database,record,...(host.slot?[host.slot]:[])])
  });
}
