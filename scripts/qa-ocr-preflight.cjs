const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const base = process.env.QA_BASE_URL;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    assert.equal(process.env.QA_LIVE_OCR_PROBE, '1');
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext();
        const page = await context.newPage();
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        const result = await page.evaluate(async () => {
            const token = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN=')).split('=').slice(1).join('=');
            const checks = [];
            for (let i = 0; i < 2; i++) {
                const response = await fetch('/dashboard/identity_test.php', {
                    method: 'POST', headers: { 'X-XSRF-TOKEN': decodeURIComponent(token), Accept: 'application/json' },
                    body: new URLSearchParams({ action: 'ocr_preflight' }),
                });
                const data = await response.json();
                checks.push([response.status, data.ok === true, data.cached === true,
                    data.message?.includes('Konfigurasi') ? 'configuration' : 'provider']);
                if (!data.ok) break;
            }
            return checks;
        });
        console.log('OCR preflight', JSON.stringify(result));
        assert.deepEqual(result.map(row => row.slice(0, 3)), [[200, true, false], [200, true, true]]);
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error.name, error.stack?.split('\n').find(s => s.includes('qa-ocr-preflight.cjs'))); process.exitCode = 1; });
