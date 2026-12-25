const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 800 } });
        page.setDefaultTimeout(15000);
        page.setDefaultNavigationTimeout(15000);
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA Queue User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        console.log('Login QA berhasil.');
        const workerResponse = page.waitForResponse(response => response.url().includes('/ajax/ai_queue_work.php') && response.request().method() === 'POST', { timeout: 15000 });
        workerResponse.catch(() => {});
        await page.goto(base + '/dashboard/ai_queue_wait.php?job_id=' + process.env.QA_JOB_ID);
        console.log('Halaman antrean dibuka.');
        const response = await workerResponse;
        assert.equal(response.status(), 200);
        assert.equal(response.request().method(), 'POST');
        console.log('Worker cadangan merespons.');
        await page.getByText('Permintaan tidak berhasil.').waitFor();
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        assert.deepEqual(errors, []);
        console.log('Lulus: browser memicu worker dengan CSRF dan menampilkan status akhir.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
