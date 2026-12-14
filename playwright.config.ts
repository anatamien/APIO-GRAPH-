import { defineConfig } from '@playwright/test';
const port=process.env.APIO_TEST_PORT??'1420',url=`http://127.0.0.1:${port}`;
export default defineConfig({testDir:'tests/e2e',fullyParallel:false,workers:1,use:{baseURL:url,channel:process.env.PLAYWRIGHT_CHANNEL??'msedge',viewport:{width:1440,height:900},trace:'retain-on-failure'},webServer:{command:`npm run dev -- --port ${port}`,url,reuseExistingServer:!process.env.APIO_TEST_PORT},reporter:[['list'],['json',{outputFile:'test-results/results.json'}]]});
