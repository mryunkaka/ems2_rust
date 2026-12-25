const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Specialist Manager');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(process.env.QA_BASE_URL + '/dashboard/specialist-medics');
        const table = page.getByRole('table');
        await table.waitFor();
        assert.equal(await table.getByRole('columnheader').count(), 11);
        assert.equal(await table.locator('tbody tr').count(), 10);
        await page.getByRole('button', { name: 'Berikutnya' }).click();
        assert.equal(await table.locator('tbody tr').count(), 2);
        await page.getByPlaceholder('Cari nama, NIK, atau nomor HP').fill('QA Medic 12');
        assert.equal(await table.locator('tbody tr').count(), 1);
        await table.getByRole('button', { name: /Nama/ }).click();
        assert.equal(await table.getByRole('columnheader', { name: /Nama/ }).getAttribute('aria-sort'), 'ascending');
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
        assert.deepEqual(errors, []);
        console.log('Specialist Medics browser QA passed.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
