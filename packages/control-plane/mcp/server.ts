// Integration draft. No default Worker export: must be mounted behind verified OAuth.
// SDK versions and real transport tests are required before deployment.
import { McpServer } from "@modelcontextprotocol/server";
import { createMcpHandler, getMcpAuthContext } from "agents/mcp/server";
import { discover } from "../../compute/docker/discovery.mjs";
import { publicStatus, discoverySummary } from "./read-tools.mjs";

type Env = {
  OWNER_SUBJECT?: string;
  DOCKER_READ_ENABLED?: string;
  DOCKER_SANDBOX_USERNAME?: string;
  DOCKER_SANDBOX_PAT?: string;
};

export function createAuthenticatedHandler(env: Env) {
  return createMcpHandler(() => {
    const server = new McpServer({name:"infrastructure-mcp",version:"0.1.0"});
    const identity = (scopes: unknown) => ({
      subject: getMcpAuthContext()?.props.userId,
      scopes: Array.isArray(scopes) ? scopes : [],
    });
    server.registerTool("get_system_status", {
      description:"Read the disabled Infrastructure builder configuration.",
      inputSchema:{},
      annotations:{readOnlyHint:true, destructiveHint:false}
    }, async (_args, context) => ({
      content:[{type:"text",text:JSON.stringify(publicStatus(identity(context.http?.authInfo?.scopes),env.OWNER_SUBJECT))}]
    }));
    server.registerTool("docker_discovery_summary", {
      description:"Read sanitized Docker capabilities and inventory counts. No mutation.",
      inputSchema:{},
      annotations:{readOnlyHint:true, destructiveHint:false,openWorldHint:true}
    }, async (_args, context) => ({
      content:[{type:"text",text:JSON.stringify(await discoverySummary(identity(context.http?.authInfo?.scopes),env,discover))}]
    }));
    return server;
  },{route:"/mcp",corsOptions:false});
}
