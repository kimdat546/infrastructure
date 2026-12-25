import { defineConfig } from '@playwright/test';
// Service workers are blocked by default because page.route() cannot see requests a worker
// handles; e2e/pwa.spec.ts opts back in to test the worker itself.
const env=(globalThis as {process?:{env?:Record<string,string|undefined>}}).process?.env;
const port=env?.INFRA_TEST_PORT??'4173';
const localChromium=(globalThis as {process?:{env?:Record<string,string|undefined>}}).process?.env?.INFRA_CHROMIUM_PATH;
export default defineConfig({testDir:'./e2e',workers:1,retries:0,use:{baseURL:'http://127.0.0.1:'+port,browserName:'chromium',serviceWorkers:'block',launchOptions:localChromium?{executablePath:localChromium}:{}},webServer:{command:'npm run preview -- --port '+port+' --strictPort',url:'http://127.0.0.1:'+port,reuseExistingServer:false,timeout:30000}});
