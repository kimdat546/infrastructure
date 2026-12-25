// Bundled only by the offline FinOps browser smoke, never by release packaging.
import assets from './assets.js';
import {readApi,supplemental} from './worker-data';
import {createDashboardWorker} from './worker-http';

export function fixtureWorker(projection:unknown) {
  const worker=createDashboardWorker({assets,readApi,supplemental,
    // Hardcoded independently of the projection, request and verified grant.
    readSyntheticBilling:()=>({owner:'owner@example.test',expectedAccount:'fixture-user',
      expectedPeriod:new Date().toISOString().slice(0,7),projection})
  });
  return {fetch(request:Request,env:Parameters<typeof worker.fetch>[1]) {
    // As in the release acceptance test, restore the simulated edge Host
    // after Miniflare's loopback transport substituted its socket address.
    const routed=new Request(request);
    routed.headers.set('host',new URL(routed.url).host);
    return worker.fetch(routed,env);
  }};
}
