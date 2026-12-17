// Offline JS oracle; output fixed TSV. No credential, network, or cloud dispatch.
import { estimateCompute } from '../packages/compute/docker/guards.mjs';
import { estimate } from '../packages/compute/docker/lifecycle.mjs';
import { assessCredit } from '../packages/compute/docker/credit.mjs';
import { writeFileSync } from 'node:fs';
const lines = ['# docker parity v1: kind followed by tab-separated fields'];
for (const size of ['micro','small','medium','large','xl']) {
  for (const seconds of [1,300,3600,86400]) {
    lines.push(['rate',size,seconds,estimateCompute({size,seconds}).micro_usd,Math.round(estimate(size,seconds)*1e6)].join('\t'));
  }
}
const base = {snapshotMicrousd:185350000,observedAt:1000,expiresAt:200000000,now:1000,eligible:true,accountMatched:true,ledgerComplete:true,inventoryComplete:true,untrackedUsageBoundMicrousd:0};
for (const balance of [0,569999,570000,10569999,10570000,25569999,25570000,25570001,50570000,50570001,185350000]) {
  for (const untracked of [0,2000000]) {
    const result = assessCredit({...base,snapshotMicrousd:balance,untrackedUsageBoundMicrousd:untracked});
    lines.push(['credit',balance,untracked,result.remainingMicrousd,result.estimatedAfterNextMicrousd,result.alert,result.canReserve].join('\t'));
  }
}
const result = lines.join('\n')+'\n';
if (process.argv.length === 3 && process.argv[2] === '--write') {
  writeFileSync(new URL('../fixtures/migration/docker-parity.tsv',import.meta.url),result);
} else if (process.argv.length === 2) {
  process.stdout.write(result);
} else { throw Error('expected no arguments or --write'); }
