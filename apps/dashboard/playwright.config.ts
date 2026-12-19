import { defineConfig } from '@playwright/test';
// Service workers are blocked by default because page.route() cannot see requests a worker
// handles; e2e/pwa.spec.ts opts back in to test the worker itself.
export default defineConfig({testDir:'./e2e',workers:1,retries:0,use:{baseURL:'http://127.0.0.1:4173',browserName:'chromium',serviceWorkers:'block'},webServer:{command:'npm run preview -- --port 4173 --strictPort',url:'http://127.0.0.1:4173',reuseExistingServer:false,timeout:30000}});
