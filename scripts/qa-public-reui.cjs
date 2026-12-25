const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
const base = process.env.QA_BASE_URL;
assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
const routes = ['/', '/login', '/public/letter-request', ...[
    'index', 'ga_recruitment', 'recruitment_closed', 'recruitment_done',
    'recruitment_form', 'recruitment_form_assistant_manager', 'ai_test', 'surat_instansi', 'pindah',
].map(name => '/public/' + name + '.php')];

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    const failures = [];
    try {
        for (const [width, height] of [[375,812],[768,1024],[1366,768],[1440,900],[1920,1080]]) {
            const page = await browser.newPage({ viewport:{width,height}, colorScheme:width===768 || width===1440?'dark':'light' });
            page.on('pageerror', error => failures.push([width, new URL(page.url()).pathname, error.name]));
            for (const route of routes) {
                const response = await page.goto(base+route,{waitUntil:'domcontentloaded'});
                await page.waitForTimeout(350);
                const state = await page.evaluate(() => ({
                    overflow: document.documentElement.scrollWidth > innerWidth+2,
                    empty: !document.body.innerText.trim(),
                    path: location.pathname,
                }));
                console.log(width, route, response.status(), state.path);
                if (!response.ok() || state.overflow || state.empty) failures.push([width, route, response.status(), state]);
                if (process.env.QA_SCREEN_DIR) await page.screenshot({
                    path: process.env.QA_SCREEN_DIR + '/public-' + width + route.replaceAll('/', '-') + '.jpg',
                    animations: 'disabled',
                });
            }
            await page.close();
        }
        assert.deepEqual(failures, []);
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
