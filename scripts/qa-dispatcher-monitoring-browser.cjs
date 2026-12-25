const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext();
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Monitoring User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(process.env.QA_BASE_URL + '/dashboard/dispatcher-monitoring?range=today');
            const row = page.getByRole('row').filter({ hasText: 'QA Monitoring User' });
            await row.waitFor();
            assert.match(await row.innerText(), /100%/);
            await row.getByRole('button', { name: 'Riwayat' }).click();
            const dialog = page.getByRole('dialog');
            await dialog.waitFor();
            assert.match(await dialog.innerText(), /QA-DSP/);
            assert.match(await dialog.innerText(), /Respon Lapangan/);
            assert.match(await dialog.innerText(), /Koordinat: 123,456/);
            assert.equal(await dialog.getByRole('columnheader').count(), 6);
            assert.deepEqual(errors, []);
            console.log('Dispatcher monitoring verified at', width);
        }
        await context.close();
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
