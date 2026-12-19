import assert from 'node:assert/strict';
import {test} from 'node:test';
import {lockedVersions} from './miniflare-qa.ts';

// In-memory version/lock shapes for the gate, not npm install artifacts.
const integrity='sha512-'+Buffer.alloc(64).toString('base64');
const manifest={devDependencies:{miniflare:'^3.1.2'}};
const selected={version:'3.1.2',integrity,resolved:'https://registry.example.test/miniflare/-/miniflare-3.1.2.tgz'};
const worker={version:'1.1.2',integrity,resolved:'https://registry.example.test/workerd/-/workerd-1.1.2.tgz'};
const lock={lockfileVersion:3,packages:{'':manifest,'node_modules/miniflare':selected,'node_modules/workerd':worker}};
test('preflight resolves exact v3 and workerd metadata from a reviewed npm lock',()=>{
  assert.deepEqual(lockedVersions(manifest,lock),{miniflare:'3.1.2',workerd:'1.1.2'});
  assert.deepEqual(lockedVersions(manifest,{...lock,lockfileVersion:2}),{miniflare:'3.1.2',workerd:'1.1.2'});
});
test('preflight rejects wrong major, unpinned installs, links and missing integrity',()=>{
  for (const bad of [{...selected,version:'4.1.2'},{...selected,version:'^3.1.2'},
    {...selected,integrity:''},{...selected,link:true}])
    assert.throws(()=>lockedVersions(manifest,{...lock,packages:{...lock.packages,'node_modules/miniflare':bad}}),/runner lock/);
  assert.throws(()=>lockedVersions(manifest,{...lock,packages:{...lock.packages,'node_modules/workerd':{version:worker.version}}}),/workerd/);
  assert.throws(()=>lockedVersions({devDependencies:{miniflare:'4'}},lock),/must agree/);
  assert.throws(()=>lockedVersions(manifest,{...lock,lockfileVersion:1}),/must agree/);
});
test('runner lock requires an HTTPS tarball origin for both packages',()=>{
  for(const name of ['node_modules/miniflare','node_modules/workerd'] as const){
    for(const resolved of [undefined,'file:./prepared.tgz','http://registry.example.test/prepared.tgz']){
      const packages={...lock.packages,[name]:{...lock.packages[name],resolved}};
      assert.throws(()=>lockedVersions(manifest,{...lock,packages}),/HTTPS tarball/);
    }
  }
});
