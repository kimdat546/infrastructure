// Read-only resource inventory. Auth exchange is not provisioning.
const AUTH="https://hub.docker.com/v2/auth/token", LIST="https://public-api.docker.com/v0/sandboxes";
function obj(v){return v!==null&&typeof v==="object"&&!Array.isArray(v)}
function secret(v){return typeof v==="string"&&v.length>0&&v.length<=8192&&!/\s/.test(v)}
function fail(error,http_status=null,auth_http_status=null,stage="configuration",diagnostic=null){return {status:"unavailable",error,http_status,auth_http_status,stage,diagnostic,inventory:null}}
async function listDockerSandboxes({username,pat,approvedReadOnly=false},{fetcher=globalThis.fetch,signalFactory=()=>AbortSignal.timeout(10000)}={}){
 if(approvedReadOnly!==true)return fail("explicit_read_approval_required");
 if(typeof username!=="string"||!/^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}$/.test(username)||!secret(pat))return fail("invalid_credentials_config");
 let access,authStatus=null;
 try{
  const r=await fetcher(AUTH,{method:"POST",redirect:"error",headers:{"Content-Type":"application/json",Accept:"application/json"},body:JSON.stringify({identifier:username,secret:pat}),signal:signalFactory()});
  authStatus=r.status;
  if(!r.ok)return fail("auth_http_error",r.status,authStatus,"authentication");
  access=(await r.json())?.access_token;
  if(!secret(access))return fail("invalid_auth_response",r.status,authStatus,"authentication");
 }catch{return fail("auth_network_or_response_error",null,authStatus,"authentication")}
 try{
  const r=await fetcher(LIST,{method:"GET",redirect:"error",headers:{Authorization:"Bearer "+access,Accept:"application/json"},signal:signalFactory()});
  if(!r.ok)return fail("list_http_error",r.status,authStatus,"list");
  const body=await r.json();
  const candidates=Array.isArray(body)?[body]:obj(body)?[body.sandboxes,body.items].filter(Array.isArray):[];
  if(candidates.length!==1||candidates[0].some(v=>!obj(v)))return fail("unrecognized_list_shape",r.status,authStatus,"list",{body_type:Array.isArray(body)?"array":body===null?"null":typeof body,sandboxes_is_array:Array.isArray(body?.sandboxes),items_is_array:Array.isArray(body?.items)});
  const count=candidates[0].length;
  const declared=obj(body)&&Number.isSafeInteger(body.total_count)&&body.total_count>=count?body.total_count:null;
  const cursor=obj(body)&&Object.hasOwn(body,"next_page_cursor")?(typeof body.next_page_cursor==="string"&&body.next_page_cursor.length>0?true:null):null;
  return {status:"partial",http_status:r.status,auth_http_status:authStatus,stage:"list",error:null,inventory:{returned_count:count,reported_total_count:declared,next_cursor_present:cursor,complete:false,account_identity_verified:false,active_count:null,credit_balance_usd:null}};
 }catch{return fail("list_network_or_response_error",null,authStatus,"list")}
}
export { listDockerSandboxes };
