const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 800 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA Queue User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        const heartbeat = page.waitForResponse(response => response.url().endsWith('/dashboard/heartbeat') && response.request().method() === 'POST');
        heartbeat.catch(() => {});
        await page.goto(base + '/dashboard/medical-records/source');
        await page.getByText('Periode awal tujuh hari.').waitFor();
        const heartbeatResponse = await heartbeat;
        assert.equal(heartbeatResponse.status(), 200);
        assert.ok((await heartbeatResponse.request().allHeaders())['x-xsrf-token']);
        await page.getByRole('link', { name: 'Berikutnya' }).click();
        await page.getByText('Halaman 2 · 1 data').waitFor();
        const url = new URL(page.url());
        assert.equal(url.searchParams.has('from'), false);
        assert.equal(url.searchParams.has('to'), false);
        assert.equal(await page.getByText('MR-OLD-QA').count(), 0);
        await page.getByLabel('Cari', { exact: true }).fill('QA Old');
        await page.getByRole('button', { name: 'Cari' }).click();
        await page.getByText('MR-OLD-QA').waitFor();
        assert.deepEqual(errors, []);
        console.log('Lulus: pagination mempertahankan periode awal dan pencarian menemukan riwayat lama.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
