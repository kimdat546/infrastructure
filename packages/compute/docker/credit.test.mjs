import {test} from 'node:test';
import assert from 'node:assert/strict';
import {assessCredit} from './credit.mjs';
const base={snapshotMicrousd:185350000,observedAt:1000,expiresAt:200000000,now:1000,eligible:true,accountMatched:true,ledgerComplete:true,inventoryComplete:true,untrackedUsageBoundMicrousd:0};
test('reserves full TTL estimate and does not authorize execution',()=>{const r=assessCredit(base);assert.equal(r.estimatedAfterNextMicrousd,184780000);assert.equal(r.canReserve,true);assert.equal(r.liveAllowed,false)});
test('unknown and stale evidence block',()=>{for(const changes of [{eligible:false},{now:3601001},{untrackedUsageBoundMicrousd:null},{inventoryComplete:false},{expiresAt:86401000}])assert.equal(assessCredit({...base,...changes}).canReserve,false)});
test('warning critical and floor include next reservation',()=>{for(const [snapshotMicrousd,alert] of [[50570000,'warning'],[25570000,'critical'],[10569999,'block']])assert.equal(assessCredit({...base,snapshotMicrousd}).alert,alert);assert.equal(assessCredit({...base,snapshotMicrousd:10570000}).canReserve,true)});
test('debits and outstanding reservations block concurrent job',()=>{const r=assessCredit({...base,untrackedUsageBoundMicrousd:2000000,charges:[{id:'a',microusd:1000000}],reservations:[{id:'b',microusd:570000}]});assert.equal(r.remainingMicrousd,181780000);assert.equal(r.canReserve,false)});
test('duplicate and overflow fail closed',()=>{assert.equal(assessCredit({...base,charges:[{id:'a',microusd:1}],reservations:[{id:'a',microusd:1}]}).status,'unknown');assert.equal(assessCredit({...base,untrackedUsageBoundMicrousd:Number.MAX_SAFE_INTEGER,charges:[{id:'a',microusd:1}]}).status,'unknown')});
