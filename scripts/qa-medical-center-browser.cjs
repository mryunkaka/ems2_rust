const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Center Staff');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(process.env.QA_BASE_URL + '/dashboard/medical-center-records');
            await page.getByRole('heading', { name: 'Medical Center Records' }).waitFor();
            assert.match(await page.getByRole('alert').innerText(), /perlu ditinjau/);
            assert.equal(await page.getByRole('table').getByRole('columnheader').count(), 13);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
            await page.getByRole('textbox', { name: 'Cari rekam medis' }).fill('QA Patient');
            await page.getByRole('button', { name: 'Cari', exact: true }).click();
            await page.getByText('QA Patient', { exact: true }).waitFor();
        }
        assert.deepEqual(errors, []);
        console.log('Medical Center browser QA passed at 375, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
