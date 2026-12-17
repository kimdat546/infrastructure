// Native Node test runner; minimal local types avoid adding a runtime dependency.
declare function require(name: string): unknown;
declare const process: { env: Record<string, string | undefined> };
const { test } = require('node:test') as { test(name: string, run: () => void): void };
const assert = require('node:assert/strict') as {
  equal(actual: unknown, expected: unknown): void;
  deepEqual(actual: unknown, expected: unknown): void;
  match(actual: string, expected: RegExp): void;
  doesNotMatch(actual: string, expected: RegExp): void;
  throws(run: () => unknown, expected?: RegExp): void;
  ok(value: unknown, message?: string): void;
};
const fs = require('node:fs') as { readFileSync(path: string, encoding: 'utf8'): string };
const { decodeDashboardDemo } = require('./dashboard-contract.js') as typeof import('./dashboard-contract');
const { renderGallery } = require('./gallery.js') as typeof import('./gallery');
type Mutable<T> = { [K in keyof T]: T[K] extends object ? Mutable<T[K]> : unknown };
type Fixture = Mutable<import('./dashboard-contract').DashboardDemo> & { secret?: unknown };
const fixture = (): Fixture => JSON.parse(fs.readFileSync(process.env.DEMO_JSON!, 'utf8')) as Fixture;
test('Rust CLI output validates and keeps zero distinct from unknown',()=>{
  const d=decodeDashboardDemo(fixture());
  assert.equal(d.github.reported_net_amount,0);
  assert.equal(d.github.remaining_compute_credit_usd,null);
  assert.equal(d.cloudflare.returned_subscription_sum_usd,0);
  assert.equal(d.policy.new_jobs_allowed,false);
});
test('rejects future versions, live claims, unsafe flags, malformed values and unknown fields',()=>{
  const mutations: ((x: Fixture) => void)[] = [x=>x.schema_version=2,x=>x.source='live',x=>x.policy.new_jobs_allowed=true,x=>x.github.reported_net_amount='0',x=>x.as_of_utc='2026-02-30',x=>x.cloudflare.until_exclusive_utc='2026-12-18',x=>x.secret='example',x=>x.github.usage_endpoint='denied'];
  for (const mutate of mutations) {
    const x=fixture();mutate(x);assert.throws(()=>decodeDashboardDemo(x));
  }
});
test('gallery renders demo evidence, tactile tokens, themes, semantic controls',()=>{
  const html=renderGallery(fixture());
  for(const expected of ['Synthetic demo','Unknown','Not live telemetry','id="dark"','id="light"','<th scope="col">','<button disabled','prefers-reduced-motion','#EBA332','<details>']) assert.ok(html.includes(expected),expected);
  assert.doesNotMatch(html,/<script|fixture-token|https?:\/\//);
});

export {};
