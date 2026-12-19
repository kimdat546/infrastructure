// infra-mcp-dev Worker entry (not deployed by this repository). Cloudflare/Web
// Crypto adapter only: fetch the Access JWKS from the fixed issuer route, verify
// the RS256 signature of Cf-Access-Jwt-Assertion, then hand the request to Rust
// (infra-mcp-edge) which owns claims, client allowlist, protocol, per-client
// rate limit and audit. Read-only; READ_ENABLED must be exactly "true".
export interface McpEnv {
  ISSUER?: string; AUDIENCE?: string; OWNER?: string; RESOURCE?: string;
  READ_ENABLED?: string; SERVICE_TOKENS?: string;
  RATE_LIMIT_PER_MINUTE?: string; RATE_LIMIT_OVERRIDES?: string;
}
interface Rust { memory: WebAssembly.Memory; mcp_input(len: number): number; mcp_handle(): bigint }
type Out = { status: number; headers: Record<string, string>; body: string | null; audit: unknown };

const MAX_BODY = 16_384;
const algorithm = { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' };
const decoder = new TextDecoder('utf-8', { fatal: true });
const ENV_KEYS = ['ISSUER', 'AUDIENCE', 'OWNER', 'RESOURCE', 'READ_ENABLED', 'SERVICE_TOKENS',
  'RATE_LIMIT_PER_MINUTE', 'RATE_LIMIT_OVERRIDES'] as const;
// Never forwarded to Rust or logs: Access consumes service-token secrets at the edge.
const DROP = new Set(['cf-access-client-secret', 'cookie']);

// One instance per isolate so the per-client limiter persists between requests.
let module: WebAssembly.Module | undefined;
let rust: Rust | undefined;
export function useModule(m: WebAssembly.Module) {
  if (module !== m) { module = m; rust = undefined; }
}
function instance(): Rust {
  if (!module) throw Error('wasm module not set');
  return rust ??= new WebAssembly.Instance(module).exports as unknown as Rust;
}

function b64url(input: string): Uint8Array<ArrayBuffer> {
  if (!/^[A-Za-z0-9_-]+$/.test(input)) throw Error('b64');
  const raw = atob(input.replace(/-/g, '+').replace(/_/g, '/'));
  return Uint8Array.from(raw, c => c.charCodeAt(0));
}

type Keys = { body: string; byKid: Map<string, { n: string; key: CryptoKey }> };
let cache: { issuer: string; loaded: number; keys: Keys } | undefined;
async function loadKeys(issuer: string, fetcher: typeof fetch): Promise<Keys | null> {
  const now = Date.now();
  if (cache && cache.issuer === issuer && now >= cache.loaded && now - cache.loaded < 300_000) return cache.keys;
  if (!/^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.cloudflareaccess\.com$/.test(issuer)) return null;
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 5000);
  try {
    const r = await fetcher(issuer + '/cdn-cgi/access/certs', {
      redirect: 'manual', signal: controller.signal, headers: { accept: 'application/json' },
    });
    if (r.status !== 200 || r.redirected || !r.body) return null;
    const reader = r.body.getReader();
    const buf = new Uint8Array(65_536);
    let size = 0;
    for (;;) {
      const part = await reader.read();
      if (part.done) break;
      if (size + part.value.length > buf.length) { await reader.cancel(); return null; }
      buf.set(part.value, size);
      size += part.value.length;
    }
    const body = decoder.decode(buf.subarray(0, size));
    const { keys } = JSON.parse(body);
    if (!Array.isArray(keys) || keys.length < 1 || keys.length > 16) return null;
    const byKid = new Map<string, { n: string; key: CryptoKey }>();
    for (const k of keys) {
      if (typeof k?.kid !== 'string' || byKid.has(k.kid) || k.kty !== 'RSA' || k.e !== 'AQAB' ||
          typeof k.n !== 'string' || k.n.length > 1024 ||
          ['d', 'p', 'q', 'dp', 'dq', 'qi', 'oth', 'k'].some(x => x in k)) return null;
      const key = await crypto.subtle.importKey('jwk', { kty: 'RSA', n: k.n, e: 'AQAB', alg: 'RS256', ext: true },
        algorithm, false, ['verify']);
      if ((key.algorithm as RsaHashedKeyAlgorithm).modulusLength < 2048) return null;
      byKid.set(k.kid, { n: k.n, key });
    }
    const result = { body, byKid };
    cache = { issuer, loaded: now, keys: result };
    return result;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

/// Returns the modulus (base64url) whose key verified this exact assertion, else null.
async function verifiedModulus(token: string | null, keys: Keys | null): Promise<string | null> {
  if (!token || !keys || token.length > 16_384) return null;
  const parts = token.split('.');
  if (parts.length !== 3) return null;
  try {
    const header = JSON.parse(decoder.decode(b64url(parts[0])));
    if (header?.alg !== 'RS256' || typeof header.kid !== 'string') return null;
    const entry = keys.byKid.get(header.kid);
    if (!entry) return null;
    const ok = await crypto.subtle.verify(algorithm, entry.key, b64url(parts[2]),
      new TextEncoder().encode(parts[0] + '.' + parts[1]));
    return ok ? entry.n : null;
  } catch {
    return null;
  }
}

export function call(input: object): Out {
  const w = instance();
  const bytes = new TextEncoder().encode(JSON.stringify(input));
  const ptr = w.mcp_input(bytes.length);
  new Uint8Array(w.memory.buffer, ptr, bytes.length).set(bytes);
  const packed = w.mcp_handle();
  const start = Number(packed >> 32n), len = Number(packed & 0xffffffffn);
  return JSON.parse(decoder.decode(new Uint8Array(w.memory.buffer, start, len)));
}

export async function handle(request: Request, env: McpEnv, fetcher: typeof fetch = fetch,
  log: (line: string) => void = console.log): Promise<Response> {
  const length = Number(request.headers.get('content-length') ?? '0');
  let body: string | null = null;
  if (request.method === 'POST' && (!Number.isSafeInteger(length) || length <= MAX_BODY)) {
    const raw = new Uint8Array(await request.arrayBuffer());
    body = raw.length <= MAX_BODY ? new TextDecoder().decode(raw) : 'x'.repeat(MAX_BODY + 1);
  }
  const token = request.headers.get('cf-access-jwt-assertion');
  const keys = token && env.READ_ENABLED === 'true' ? await loadKeys(env.ISSUER ?? '', fetcher) : null;
  const verified_n = await verifiedModulus(token, keys);
  const headers: [string, string][] = [];
  request.headers.forEach((v, k) => { if (!DROP.has(k)) headers.push([k, v]); });
  const safeEnv: Record<string, string> = {};
  for (const k of ENV_KEYS) if (typeof env[k] === 'string') safeEnv[k] = env[k] as string;
  const out = call({
    now: Math.floor(Date.now() / 1000), env: safeEnv,
    request: { method: request.method, target: request.url, headers, body },
    jwks: keys?.body ?? null, verified_n,
  });
  if (out.audit) log(JSON.stringify({ type: 'mcp_audit', ...(out.audit as object) }));
  return new Response(out.body, { status: out.status, headers: out.headers });
}
