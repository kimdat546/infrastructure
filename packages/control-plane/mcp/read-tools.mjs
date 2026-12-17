// Offline-tested tool policy. Identity must come from verified OAuth middleware, never tool arguments.
function authorized(identity, owner) {
  return typeof owner === 'string' && owner.length > 0 &&
    identity?.subject === owner && Array.isArray(identity.scopes) &&
    identity.scopes.includes('infra:read');
}
export function publicStatus(identity, owner) {
  if (!authorized(identity, owner)) return {error:'forbidden'};
  return {service:'infrastructure-mcp',mode:'read_only',execution_enabled:false,development_builder:'large',credit_reserve_microusd:570000,credit_balance_microusd:null};
}
export async function discoverySummary(identity, env, discover) {
  if (!authorized(identity, env.OWNER_SUBJECT)) return {error:'forbidden'};
  if (env.DOCKER_READ_ENABLED !== 'true') return {error:'discovery_disabled'};
  if (!env.DOCKER_SANDBOX_USERNAME || !env.DOCKER_SANDBOX_PAT) return {error:'credential_unconfigured'};
  try {
    const r=await discover({username:env.DOCKER_SANDBOX_USERNAME,pat:env.DOCKER_SANDBOX_PAT,approvedReadOnly:true});
    const endpointStatus=e=>['observed','unavailable','invalid_or_network_error'].includes(e?.status)?e.status:'unknown';
    const http=n=>Number.isInteger(n)&&n>=100&&n<=599?n:null;
    const inventory=r?.endpoints?.identity_evidence?.data;
    return {
      status:['blocked','partial'].includes(r?.status)?r.status:'unknown',
      auth_http_status:http(r?.auth_http_status),
      endpoints:Object.fromEntries(['openapi','features','identity_evidence'].map(k=>[k,{status:endpointStatus(r?.endpoints?.[k]),http_status:http(r?.endpoints?.[k]?.http_status)}])),
      returned_count:Number.isSafeInteger(inventory?.returned_count)&&inventory.returned_count>=0?inventory.returned_count:null,
      complete:false,account_identity_verified:false,ttl_verified:false,execution_enabled:false
    };
  } catch {return {error:'discovery_failed'};}
}
