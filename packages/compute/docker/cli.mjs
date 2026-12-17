import { listDockerSandboxes } from './client.mjs';
if(process.argv.length!==3||process.argv[2]!=="--approved-list"){console.error("No network request. Explicit owner approval required.");process.exitCode=1;}
else {const r=await listDockerSandboxes({username:process.env.DOCKER_SANDBOX_USERNAME,pat:process.env.DOCKER_SANDBOX_PAT,approvedReadOnly:true});console.log(JSON.stringify(r,null,2));if(r.error)process.exitCode=2;}
