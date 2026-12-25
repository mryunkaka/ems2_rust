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
        const pages = [
            ['/dashboard/consumers', 'Consumers'],
            ['/dashboard/pharmacy-summary', 'Pharmacy Summary'],
            ['/dashboard/medical-directory', 'Roxwood Medical Directory'],
            ['/dashboard/medical-records', 'Medical Records'],
        ];
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            for (const [path, title] of pages) {
                await page.goto(process.env.QA_BASE_URL + path);
                await page.getByRole('heading', { name: title, exact: true }).waitFor();
                assert.ok(await page.locator('[data-slot=frame-panel] h1').count() === 1, path);
                assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1), false, path);
            }
        }
        assert.deepEqual(errors, []);
        console.log('ReUI page headings passed on four pages at 375, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
