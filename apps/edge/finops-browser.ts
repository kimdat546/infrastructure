// Offline only. Consume the real Rust fixture CLI output, not a TS copy.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {generateKeyPairSync,sign} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {join,resolve} from 'node:path';
import {loadMiniflare} from './miniflare-qa.ts';
import {cacheKeys} from './live.ts';

const {Miniflare,Response:MfResponse}=loadMiniflare();
const requireDashboard=createRequire(resolve('apps/dashboard/package.json'));
const {chromium,expect}=requireDashboard('@playwright/test');
const {rolldown}=requireDashboard('rolldown');
const root=resolve('target/edge');
const origin='https://infra.hypercoding.dev';
const issuer='https://fixture.cloudflareaccess.com';
const owner='owner@example.test';
const audience='a'.repeat(64);
const account='fixture-user';
const period='2024-04';
const collectedAt='2024-04-16T10:20:30.000Z';
const path='/api/v1/dashboard';
const v6='application/vnd.infra.inventory.v6+json';
const optIn={accept:v6,'x-infra-view':'finops-v1'};

// Guard the actual release artifacts before running the separate test bundle.
// The existing default-Worker smoke also verifies plain v6 with this opt-in.
for (const name of ['worker.js','assets.js','api.wasm']) {
  const bytes=readFileSync(join(root,name));
  for (const marker of [account,'example-runner','example-storage','finops-browser-worker','finops-test-worker'])
    assert(!bytes.includes(marker),'FinOps browser fixture escaped into release '+name);
}

const stdout=execFileSync(resolve('target/debug/infra'),['finops','github','--fixture'],
  {encoding:'utf8',env:{},timeout:5_000,maxBuffer:1_048_576});
const projection=JSON.parse(stdout);
assert.equal(projection.source,'github_usage_summary');
assert.equal(projection.account,account);
assert.equal(projection.period,period);
assert.equal(projection.collected_at,collectedAt);
assert.equal(projection.currency,null);
assert.equal(projection.net_amount,0.00000000025);

// Generate a separate test module in memory. The release worker.js is not
// modified or loaded here; the preceding release acceptance test covers it.
const bundle=await rolldown({input:'apps/edge/finops-browser-worker.ts',
  external:['./assets.js','./api.wasm'],platform:'neutral',moduleTypes:{'.graphql':'text'}});
let workerSource:string;
try {
  const {output}=await bundle.generate({format:'es'});
  assert.equal(output.length,1);
  assert.equal(output[0].type,'chunk');
  workerSource=output[0].code;
} finally { await bundle.close(); }

const {publicKey,privateKey}=generateKeyPairSync('rsa',{modulusLength:2048});
const jwk={...publicKey.export({format:'jwk'}),alg:'RS256',use:'sig',kid:'finops-test'};
const b64=(x:object)=>Buffer.from(JSON.stringify(x)).toString('base64url');
function issue(email:string,seconds=600) {
  const now=Math.floor(Date.now()/1000);
  const claims={iss:issuer,aud:[audience],email,type:'app',sub:'fixture-member',
    iat:now-10,nbf:now-10,exp:now+seconds};
  const signed=b64({alg:'RS256',typ:'JWT',kid:jwk.kid})+'.'+b64(claims);
  return signed+'.'+sign('RSA-SHA256',Buffer.from(signed),privateKey).toString('base64url');
}

let certRequests=0;
let unexpectedEgress=0;
const mf=new Miniflare({
  host:'127.0.0.1',cf:false,compatibilityDate:'2026-07-30',modulesRoot:root,
  modules:[
    {type:'ESModule',path:join(root,'finops-test-entry.js'),
      contents:"import {fixtureWorker} from './finops-test-worker.js'; export default fixtureWorker(JSON.parse("
        +JSON.stringify(stdout)+"));"},
    {type:'ESModule',path:join(root,'finops-test-worker.js'),contents:workerSource},
    {type:'ESModule',path:join(root,'assets.js')},
    {type:'CompiledWasm',path:join(root,'api.wasm')}
  ],
  bindings:{ISSUER:issuer,AUDIENCE:audience,OWNER:owner},
  outboundService(req:Request) {
    if (req.url!==issuer+'/cdn-cgi/access/certs' || req.method!=='GET' ||
        req.headers.has('cf-access-jwt-assertion') || req.headers.has('cookie')) {
      unexpectedEgress++;
      return new Response(null,{status:502});
    }
    certRequests++;
    return Response.json({keys:[jwk]});
  }
});
try {
  const loopback=await mf.ready;
  assert.equal(loopback.hostname,'127.0.0.1');
  const midnight=Math.floor(Date.now()/86_400_000)*86_400-2*86_400;
  const inventory=[midnight+43_200,11,2,-1,3,4,5,0,9,4,2,5,3,1,0,7,0,0,0,1234,3,456,22,0,2];
  const days=Array.from({length:30},(_,i)=>[midnight-(30-i)*86_400,100+i,0,i]);
  // Seed the live-data Cache API record (no provider tokens here, so no refresh egress).
  await (await mf.getCaches()).default.put(cacheKeys.data,new MfResponse(JSON.stringify({inventory,days}),
    {headers:{'content-type':'application/json','cache-control':'max-age=604800'}}));

  const service=await mf.getWorker();
  const token=issue(owner);
  const wrongOwner=issue('someone-else@example.test');
  const request=(pathname:string,jwt:string,headers:Record<string,string>)=>service.fetch(origin+pathname,{
    headers:{host:new URL(origin).host,...headers,...(jwt?{'cf-access-jwt-assertion':jwt}:{})}
  });
  const denied=async (jwt:string)=>{
    const result=await request(path,jwt,optIn);
    assert.equal(result.status,401);
    assert.equal(result.headers.get('cache-control'),'private, no-store');
    assert.deepEqual(await result.json(),{error:'request_denied'});
  };
  await denied('');
  await denied(wrongOwner);
  await denied(issue(owner,-1));
  const plain=await request(path,token,{accept:v6});
  assert.equal(plain.status,200);
  const snapshot=await plain.json();
  assert.equal(snapshot.schema_version,6);
  assert.equal(Object.hasOwn(snapshot,'github_billing_view'),false);
  const accepted=await request(path,token,optIn);
  assert.equal(accepted.status,200);
  assert.equal(accepted.headers.get('cache-control'),'private, no-store');
  assert.equal(accepted.headers.get('vary'),'Accept, X-Infra-View');
  const expiry=JSON.parse(Buffer.from(token.split('.')[1],'base64url').toString('utf8')).exp;
  assert.deepEqual(await accepted.json(),{inventory:snapshot,github_billing_view:{
    expected_account:account,expected_period:period,expires_at_unix:expiry,
    verified_monthly_summary:projection
  }});

  const browser=await chromium.launch();
  try {
    const page=await browser.newPage({serviceWorkers:'block'});
    const pageErrors:string[]=[];
    const unexpectedBrowserRequests:string[]=[];
    let dashboardReads=0;
    let browserToken=token;
    page.on('pageerror',e=>pageErrors.push(e.message));
    await page.route('**/*',async route=>{
      const incoming=route.request();
      const url=new URL(incoming.url());
      if (url.origin!==origin || incoming.method()!=='GET') {
        unexpectedBrowserRequests.push(url.origin);
        await route.abort();
        return;
      }
      const headers=incoming.headers();
      if (url.pathname===path) {
        assert.equal(headers.accept,v6);
        assert.equal(headers['x-infra-view'],'finops-v1');
        dashboardReads++;
      }
      const result=await request(url.pathname+url.search,url.pathname===path?browserToken:token,{
        accept:headers.accept??'*/*',
        ...(headers['x-infra-view']?{'x-infra-view':headers['x-infra-view']}:{})
      });
      await route.fulfill({status:result.status,headers:Object.fromEntries(result.headers),
        body:Buffer.from(await result.arrayBuffer())});
    });
    await page.goto(origin+'/finops/');
    const monthly=page.getByRole('region',{name:'Monthly account usage'});
    await expect(page.getByRole('region',{name:'Workers history'})).toBeVisible();
    await expect(monthly.getByText(account,{exact:true})).toBeVisible();
    await expect(monthly.getByText(period,{exact:true})).toBeVisible();
    await expect(monthly.getByText(collectedAt,{exact:true})).toBeVisible();
    await expect(monthly.getByText('Stale at refresh (24h+)',{exact:true})).toBeVisible();
    await expect(monthly.getByText('Currency unknown.',{exact:false})).toBeVisible();
    await monthly.getByText('Usage by SKU (2)',{exact:true}).click();
    await expect(monthly.getByRole('row',{name:/example-runner/}).getByRole('cell'))
      .toHaveText(['8','minutes','0.32','0.32','0']);
    await expect(monthly.getByRole('row',{name:/example-storage/}).getByRole('cell'))
      .toHaveText(['1.125','gigabyte-hours','0.000000000375','0.000000000125','0.00000000025']);

    // The denial is from the signed Worker, not a mocked browser response.
    browserToken=wrongOwner;
    await page.getByRole('button',{name:'Refresh evidence'}).click();
    await expect(page.getByRole('alert')).toContainText('Access denied');
    await expect(monthly).toHaveCount(0);
    await expect(page.getByRole('region',{name:'Workers history'})).toHaveCount(0);
    await expect(page.getByText(account,{exact:true})).toHaveCount(0);
    assert.equal(dashboardReads,2);
    assert.deepEqual(pageErrors,[]);
    assert.deepEqual(unexpectedBrowserRequests,[]);
  } finally { await browser.close(); }
  assert(certRequests>0);
  assert.equal(unexpectedEgress,0);
  console.log('Rust monthly fixture → signed Workerd → private Chromium FinOps passed; denied refresh cleared evidence.');
} finally { await mf.dispose(); }
