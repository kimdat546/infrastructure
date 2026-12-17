// Phase 3C: offline contract inspection and transport preparation. No live I/O.
const BASE = 'https://public-api.docker.com';
const ROUTES = Object.freeze({create:['POST','/v0/sandboxes'],inspect:['GET','/v0/sandboxes/{sandbox_id}'],exec:['POST','/v0/sandboxes/{sandbox_id}/exec'],remove:['DELETE','/v0/sandboxes/{sandbox_id}']});
const id = v => typeof v === 'string' && /^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$/.test(v);
const name = v => typeof v === 'string' && /^infra-probe-[a-f0-9]{16}$/.test(v);
const protectedNames = Object.freeze(['mono-reset-log','mono-settings-parity','web-box']);
function inspectContract(doc){
 const results={};
 for(const [key,[method,path]] of Object.entries(ROUTES)){
  const op=doc?.paths?.[path]?.[method.toLowerCase()];
  results[key]={present:!!op&&typeof op==='object',requestBodyPresent:!!op?.requestBody,responseCodes:Object.keys(op?.responses??{}).filter(k=>/^[1-5][0-9]{2}$/.test(k)).sort()};
 }
 return {openapiVersionRecognized:typeof doc?.openapi==='string'&&/^3\.[01]\.\d+$/.test(doc.openapi),operations:results,wireSchemaVerified:false,liveAllowed:false};
}
function ownership(record,row){
 return !!record&&!!row&&record.receiptBound===true&&id(record.resourceId)&&row.id===record.resourceId&&name(record.name)&&row.name===record.name&&!protectedNames.includes(row.name.toLowerCase())&&id(record.account)&&row.account===record.account&&Array.isArray(record.baselineIds)&&Array.isArray(record.baselineNames)&&!record.baselineIds.includes(row.id)&&!record.baselineNames.includes(row.name);
}
function prepareRequest(operation,{record,row}={}){
 if(!Object.hasOwn(ROUTES,operation))throw Error('operation_not_allowlisted');
 if(operation==='create'){if(record?.state!=='create_pending'||!name(record.name)||!id(record.requestKey))throw Error('create_intent_not_persisted');}
 else if(!ownership(record,row))throw Error('ownership_unverified');
 if(operation==='exec'&&(record.state!=='exec_pending'||row.status!=='running'||record.ttlVerified!==true||row.deadline!==record.deadline))throw Error('execution_gate');
 if(operation==='remove'&&!['cleanup_pending','reconcile'].includes(record.state))throw Error('cleanup_gate');
 const [method,path]=ROUTES[operation];
 return Object.freeze({method,url:BASE+path.replace('{sandbox_id}',encodeURIComponent(record.resourceId??'')),wireBody:null,wireHeaders:null,liveAllowed:false});
}
// Deliberately no fetch dependency, bearer handling, environment toggle or generic send.
function sendLive(){throw Error('phase_3c_live_transport_disabled')}
export {inspectContract,ownership,prepareRequest,sendLive,protectedNames};
