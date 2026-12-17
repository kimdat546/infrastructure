// Only server-configured Cloudflare Access issuer is allowed; never use JWT-supplied URLs.
export async function loadAccessJwks(issuer, fetcher=globalThis.fetch) {
  if(typeof issuer!=='string'||!/^https:\/\/[a-z0-9-]+\.cloudflareaccess\.com$/.test(issuer))return null;
  try {
    const r=await fetcher(issuer+'/cdn-cgi/access/certs',{method:'GET',redirect:'manual',headers:{Accept:'application/json'},signal:AbortSignal.timeout(5000)});
    // Workers supports manual redirect without a compatibility flag. Never follow a redirect.
    if(r.status!==200||r.redirected||!r.body?.getReader)return null;
    const rd=r.body.getReader();const chunks=[];let size=0;
    try{for(;;){const {done,value}=await rd.read();if(done)break;size+=value.byteLength;if(size>65536){await rd.cancel();return null;}chunks.push(value);}}finally{rd.releaseLock();}
    const buf=new Uint8Array(size);let off=0;for(const c of chunks){buf.set(c,off);off+=c.byteLength;}
    const d=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(buf));
    if(!Array.isArray(d?.keys)||d.keys.length<1||d.keys.length>16||d.keys.some(k=>!k||typeof k!=='object'||Array.isArray(k)||['d','p','q','dp','dq','qi','oth'].some(x=>Object.hasOwn(k,x))))return null;
    return {keys:d.keys};
  }catch{return null;}
}
