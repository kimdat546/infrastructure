// Resource-server JWT verification only. No token issuance or provider discovery.
// Configuration must come from trusted server bindings, never from token claims.
const decoder = new TextDecoder('utf-8', {fatal:true});
const encoder = new TextEncoder();
const safe = s => typeof s === 'string' && s.length > 0 && s.length <= 2048;
const integer = n => Number.isSafeInteger(n) && n >= 0;
function bytes(s) {
  if (!/^[A-Za-z0-9_-]+$/.test(s)) throw Error('invalid_encoding');
  const raw = atob(s.replace(/-/g,'+').replace(/_/g,'/'));
  const b = Uint8Array.from(raw,c=>c.charCodeAt(0));
  if (btoa(raw).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'') !== s) throw Error('noncanonical_encoding');
  return b;
}
function object(s) {
  const x = JSON.parse(decoder.decode(bytes(s)));
  if (!x || typeof x !== 'object' || Array.isArray(x)) throw Error('invalid_object');
  return x;
}
function https(s) {
  if (!safe(s)) return false;
  try { const u = new URL(s); return u.protocol === 'https:' && !u.username && !u.password && !u.hash && !u.search; } catch { return false; }
}
export async function verifyAccessToken(authorization, config, now) {
  try {
    const {issuer, audience, owner, jwks} = config ?? {};
    if (!https(issuer) || !https(audience) || !safe(owner) || !integer(now) || !Array.isArray(jwks?.keys) || jwks.keys.length > 16) return null;
    if (typeof authorization !== 'string' || authorization.length > 16384 || !authorization.startsWith('Bearer ')) return null;
    const token = authorization.slice(7), parts = token.split('.');
    if (parts.length !== 3) return null;
    const [h,p,s] = parts, header = object(h), claim = object(p);
    // Strict RFC 9068 access-token profile; never accept ID tokens, embedded keys or remote key URLs.
    if (header.alg !== 'RS256' || header.typ?.toLowerCase() !== 'at+jwt' || !safe(header.kid) || ['crit','jku','jwk','x5u','x5c','b64'].some(k=>Object.hasOwn(header,k))) return null;
    const keys = jwks.keys.filter(k=>k?.kid === header.kid);
    if (keys.length !== 1) return null;
    const k=keys[0];
    if (k.kty !== 'RSA' || k.alg !== 'RS256' || k.use !== 'sig' || (k.key_ops && (!Array.isArray(k.key_ops) || !k.key_ops.includes('verify'))) || Object.hasOwn(k,'d')) return null;
    if (typeof k.n !== 'string' || k.n.length > 1024 || bytes(k.n).length < 256 || k.e !== 'AQAB') return null;
    const key = await crypto.subtle.importKey('jwk',k,{name:'RSASSA-PKCS1-v1_5',hash:'SHA-256'},false,['verify']);
    if (!await crypto.subtle.verify('RSASSA-PKCS1-v1_5',key,bytes(s),encoder.encode(h+'.'+p))) return null;
    if (claim.iss !== issuer || claim.sub !== owner || claim.aud !== audience || !safe(claim.client_id) || !safe(claim.jti)) return null;
    if (!integer(claim.iat) || !integer(claim.exp) || claim.iat > now || claim.exp <= now || claim.exp <= claim.iat || claim.exp-claim.iat > 900) return null;
    if (claim.nbf !== undefined && (!integer(claim.nbf) || claim.nbf > now)) return null;
    if (typeof claim.scope !== 'string' || claim.scope.length > 1024 || !claim.scope.split(' ').includes('infra:read')) return null;
    return {subject:owner, scopes:['infra:read']};
  } catch { return null; }
}
