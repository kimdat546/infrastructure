import { demo, money } from './demo';

export type EvidenceRow = { metric: string; value: string; evidence: string };
export type Section = {
  title: string;
  description: string;
  heading: string;
  rows: EvidenceRow[];
  emptyTitle: string;
  emptyText: string;
  blockedAction: string;
  blockedReason: string;
  details: { title: string; text: string }[];
};
const unknown = (metric:string, evidence:string):EvidenceRow => ({metric,value:'Unknown',evidence});
const state = (metric:string,value:string,evidence:string):EvidenceRow => ({metric,value,evidence});

export const sections = {
  compute: {
    title:'Compute', description:'Job planning, capacity and execution evidence.',
    heading:'Execution readiness',
    rows:[
      state('New jobs','Blocked','Synthetic policy · '+(demo.policy.new_jobs_allowed?'unsupported':'no execution authorization')),
      state('GitHub CI','Not connected','No live runner or dispatch data in this preview'),
      unknown('Running jobs','No authenticated job inventory'),
      unknown('Docker eligible credit','No verified credit or capacity'),
      unknown('Active sandboxes','No verified complete inventory'),
      unknown('Cleanup receipts','No durable live journal connected')
    ],
    emptyTitle:'No job history available',emptyText:'No job records are loaded. This is not a claim that no jobs are running.',
    blockedAction:'Dispatch job',blockedReason:'Live quota, ownership and execution authorization must be verified by Rust.',
    details:[{title:'Job lifecycle',text:'Plan → verify budget and ownership → persist intent → dispatch → reconcile terminal outcome. Cleanup requires independent absence evidence.'},{title:'Compute sources',text:'GitHub Actions and Docker are candidate providers. This preview does not start or connect to either service.'}]
  },
  machines:{
    title:'Machines',description:'Host capacity and service health.',
    heading:'Machine evidence',
    rows:[
      unknown('Connected machines','No authenticated inventory'),
      unknown('CPU capacity','No current telemetry'),
      unknown('Memory available','No current telemetry'),
      unknown('Disk available','No current telemetry'),
      unknown('Service health','No health-check evidence'),
      unknown('Last successful heartbeat','Native agent not connected')
    ],
    emptyTitle:'No machine inventory loaded',emptyText:'Private host identities, addresses and running services are not included in this public synthetic preview.',
    blockedAction:'Connect machine',blockedReason:'Private-network access and least-privilege agent installation require review.',
    details:[{title:'Capacity evidence',text:'Each host needs observed time, CPU, RAM, disk and workload limits before placement.'},{title:'Existing services',text:'Existing private services must remain protected; no restarts, pruning or public administration ports.'}]
  },
  projects:{
    title:'Projects',description:'Repository, build and deployment evidence.',
    heading:'Project coverage',
    rows:[
      unknown('Accessible repositories','No authenticated GitHub inventory'),
      unknown('Active projects','No verified project registry'),
      unknown('Latest build','No connected CI result'),
      unknown('Staging deployments','No deployment inventory'),
      unknown('Production health','No health check'),
      unknown('Rollback revision','No verified deployment receipt')
    ],
    emptyTitle:'No project records loaded',emptyText:'Repositories and deployment targets are intentionally absent from this public preview.',
    blockedAction:'Deploy project',blockedReason:'Deployment target, revision, tests, budget, authorization and rollback are not verified.',
    details:[{title:'Deployment evidence',text:'Immutable revision, target, environment, outcome and health-check evidence are required.'},{title:'Rollback',text:'A rollback is a separately reviewed operation, not an automatic UI action.'}]
  },
  network:{
    title:'Network',description:'Private connectivity and edge-resource evidence.',
    heading:'Connection readiness',
    rows:[
      unknown('Private network peers','No authenticated peer inventory'),
      unknown('Connection health','No live connectivity probe'),
      unknown('DNS zones','No verified zone inventory'),
      unknown('Tunnels','No current tunnel state'),
      unknown('ACL verification','No reviewed access evidence'),
      state('Public admin access','Prohibited','Design policy · no public management endpoints')
    ],
    emptyTitle:'No network records loaded',emptyText:'Private addresses, domains, routes and ACLs are not exposed in the synthetic preview.',
    blockedAction:'Change network',blockedReason:'Network, DNS and ACL changes require separate authorization.',
    details:[{title:'Private connectivity',text:'Read-only scoped connections first; validate denied access as well as allowed access.'},{title:'Edge configuration',text:'DNS, tunnels and administrative endpoints are not modified from this dashboard.'}]
  },
  activity:{
    title:'Activity',description:'Event journal, job outcomes and audit evidence.',
    heading:'Event source readiness',
    rows:[
      state('Event ingestion','Not connected','No live event stream'),
      unknown('Last observed event','No authenticated event source'),
      unknown('Retained events','No journal query'),
      unknown('Failed jobs','No terminal outcome evidence'),
      unknown('Audit coverage','No verified event completeness')
    ],
    emptyTitle:'No live events loaded',emptyText:'An empty preview is not evidence that no events or failures occurred.',
    blockedAction:'Connect event stream',blockedReason:'Authenticated event ingestion and retention policy are not configured.',
    details:[{title:'Event fields',text:'Event, resource, UTC observation time, outcome and evidence provenance are required. Secrets and raw private logs must never be rendered.'},{title:'Journal integrity',text:'Unknown, stale and incomplete evidence remains distinct from an empty verified result.'}]
  },
  policies:{
    title:'Policies',description:'Cost, permissions and operational guardrails.',
    heading:'Policy evidence',
    rows:[
      state('Incremental cash target',money(demo.policy.incremental_cash_target_usd),'Synthetic contract · policy target, not actual spend'),
      unknown('Actual invoice','No verified invoice'),
      state('Quota baseline',demo.policy.quota_baseline_complete?'Verified':'Unverified','Synthetic contract · no provider enforcement claim'),
      state('New jobs',demo.policy.new_jobs_allowed?'Allowed':'Blocked','Synthetic contract · server authority required'),
      state('Production changes','Separate approval','Design policy · no execution path'),
      state('Public admin access','Prohibited','Design policy · no public management ports')
    ],
    emptyTitle:'No live authorization loaded',emptyText:'The frontend cannot grant permissions or change spending policy.',
    blockedAction:'Change policy',blockedReason:'Policy enforcement belongs to the Rust control plane; no mutation API is connected.',
    details:[{title:'Fail-closed cost guard',text:'Missing quota, eligibility, invoice or ownership evidence cannot be interpreted as permission or zero spend.'},{title:'Approval and audit',text:'Production, DNS, access grants and paid resource actions require their own approval and recorded evidence.'}]
  }
} satisfies Record<string,Section>;
