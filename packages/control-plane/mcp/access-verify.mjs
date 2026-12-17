// Verify Cloudflare Access application assertions, not OAuth bearer tokens.
const dec = new TextDecoder('utf-8', {fatal:true});
const enc = new TextEncoder();
const obj = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const safe = v => typeof v === 'string' && v.length > 0 && v.length <= 2048;
const ts = v => Number.isSafeInteger(v) && v >= 0;
function bytes(s) {
  if (!/^[A-Za-z0-9_-]+$/.test(s)) throw Error('encoding');
  const raw = atob(s.replace(/-/g,'+').replace(/_/g,'/'));
  if (btoa(raw).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'') !== s) throw Error('encoding');
  return Uint8Array.from(raw,c=>c.charCodeAt(0));
}
function json(s) { const v=JSON.parse(dec.decode(bytes(s))); if(!obj(v))throw Error('object'); return v; }
export async function verifyAccessAssertion(token, config, now) {
  try {
    const {issuer,audience,ownerEmail,jwks}=config??{};
    if(typeof issuer!=='string'||!/^https:\/\/[a-z0-9-]+\.cloudflareaccess\.com$/.test(issuer)||typeof audience!=='string'||!/^[a-f0-9]{64}$/.test(audience)||!safe(ownerEmail)||!ownerEmail.includes('@')||!ts(now)||!Array.isArray(jwks?.keys)||jwks.keys.length<1||jwks.keys.length>16)return null;
    if(typeof token!=='string'||token.length>16384)return null;
    const parts=token.split('.');if(parts.length!==3)return null;
    const [h,p,s]=parts,header=json(h),claim=json(p);
    if(header.alg!=='RS256'||(header.typ!==undefined&&header.typ!=='JWT')||!safe(header.kid)||['crit','jku','jwk','x5u','x5c','b64'].some(k=>Object.hasOwn(header,k)))return null;
    const keys=jwks.keys.filter(k=>k?.kid===header.kid);if(keys.length!==1)return null;
    const k=keys[0];if(k.kty!=='RSA'||(k.alg!==undefined&&k.alg!=='RS256')||(k.use!==undefined&&k.use!=='sig')||(k.key_ops!==undefined&&(!Array.isArray(k.key_ops)||!k.key_ops.includes('verify')))||['d','p','q','dp','dq','qi','oth'].some(x=>Object.hasOwn(k,x)))return null;
    if(typeof k.n!=='string'||k.n.length>1024||bytes(k.n).length<256||k.e!=='AQAB')return null;
    const key=await crypto.subtle.importKey('jwk',k,{name:'RSASSA-PKCS1-v1_5',hash:'SHA-256'},false,['verify']);
    if(!await crypto.subtle.verify('RSASSA-PKCS1-v1_5',key,bytes(s),enc.encode(h+'.'+p)))return null;
    if(claim.iss!==issuer||!Array.isArray(claim.aud)||claim.aud.length!==1||claim.aud[0]!==audience||claim.type!=='app'||claim.email!==ownerEmail||!safe(claim.sub)||Object.hasOwn(claim,'common_name'))return null;
    if(!ts(claim.iat)||!ts(claim.exp)||!ts(claim.nbf)||claim.iat>now||claim.nbf>now||claim.exp<=now||claim.exp<=claim.iat||claim.exp-claim.iat>900)return null;
    return {subject:ownerEmail,scopes:['infra:read']};
  } catch {return null;}
}
