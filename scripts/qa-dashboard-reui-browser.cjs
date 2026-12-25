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
            await page.goto(process.env.QA_BASE_URL + '/dashboard');
            await page.getByRole('heading', { name: 'Dashboard', exact: true }).waitFor();
            await page.getByLabel('Ringkasan EMS').waitFor();
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1), false);
            assert.ok(await page.getByLabel('Ringkasan EMS').locator('svg').count() >= 4);
            if (width === 1440) await page.getByText('Roxwood EMS', { exact: true }).first().waitFor();
        }
        assert.deepEqual(errors, []);
        console.log('Dashboard ReUI browser QA passed at 375, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
