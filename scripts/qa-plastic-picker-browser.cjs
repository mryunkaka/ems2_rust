const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA Plastic User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(base + '/dashboard/plastic-surgeries');
        const picker = page.getByPlaceholder('Cari nama medis...');
        await picker.fill('QA Co');
        await page.getByText('QA Co Assistant · Co. Asst').click();
        assert.equal(await picker.inputValue(), 'QA Co Assistant');
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        await picker.fill('QA Co');
        assert.equal(await page.locator('button').filter({ hasText: 'Simpan Data Operasi' }).isDisabled(), true);
        await picker.press('ArrowDown');
        await picker.press('Enter');
        assert.equal(await picker.inputValue(), 'QA Co Assistant');
        await page.getByLabel('Jenis Operasi Plastik').selectOption('Suntik Putih');
        await page.getByLabel('Alasan').fill('QA synthetic request');
        await page.getByRole('button', { name: 'Simpan Data Operasi' }).click();
        await page.getByText('QA Co Assistant', { exact: true }).waitFor();
        assert.deepEqual(errors, []);
        console.log('Plastic supervisor picker, keyboard selection and responsive layout passed.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
