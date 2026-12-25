const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const base = process.env.QA_BASE_URL;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 850 } });
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        const url = base + '/dashboard/spreadsheet-settings';
        await page.goto(url);
        await page.getByLabel('Spreadsheet ID').fill('qa_sheet-1');
        await page.getByLabel('Sheet GID').fill('0');
        const pending = page.waitForRequest(r => r.method() === 'POST' && r.url() === url);
        await page.getByRole('button', { name: 'Simpan Konfigurasi' }).click();
        const request = await pending;
        assert.deepEqual(Object.keys(request.postDataJSON()).sort(), ['sheet_gid', 'spreadsheet_id']);
        const link = page.getByRole('link', { name: 'Buka Spreadsheet' });
        await link.waitFor();
        assert.equal(await link.getAttribute('href'), 'https://docs.google.com/spreadsheets/d/qa_sheet-1/edit?gid=0#gid=0');
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 850 });
            assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 2));
        }
        await page.reload();
        assert.equal(await page.getByLabel('Sheet GID').inputValue(), '0');
        await page.getByLabel('Sheet GID').fill('1');
        assert.ok(await page.getByRole('button', { name: 'Sinkronkan Sekarang' }).isDisabled());
        console.log('Spreadsheet browser OK');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error.name, error.stack?.split('\n').find(line => line.includes('qa-spreadsheet-browser.cjs'))); process.exitCode = 1; });
