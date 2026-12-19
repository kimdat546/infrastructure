// Release entry for infra-mcp-dev. Bundled by apps/mcp/bundle.ts; deployment is a
// separate owner-reviewed step and is not performed by this repository.
import mcp from './mcp.wasm';
import {handle, useModule, type McpEnv} from './worker';

useModule(mcp);
export default { fetch: (request: Request, env: McpEnv) => handle(request, env) };
