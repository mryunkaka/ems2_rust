const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
        page.setDefaultTimeout(10000);
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA Draft User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(base + '/dashboard/medical-services');
        await page.getByRole('combobox', { name: 'Jenis Layanan' }).click();
        await page.getByRole('option', { name: 'Pingsan', exact: true }).click();
        await page.getByRole('combobox', { name: 'Detail Layanan' }).click();
        await page.getByRole('option', { name: 'RS', exact: true }).click();
        await page.getByRole('checkbox', { name: 'Head (Gauze)' }).check();
        await page.waitForFunction(() => Object.keys(localStorage).some(key => key.startsWith('medical-services-draft:') &&
            JSON.parse(localStorage.getItem(key)).fields.meds.includes('Head')));
        await page.reload();
        await page.getByText('Rancangan layanan sebelumnya dipulihkan.').waitFor();
        assert.equal(await page.getByLabel('Jenis Layanan').innerText(), 'Pingsan');
        assert.equal(await page.getByLabel('Detail Layanan').innerText(), 'RS');
        assert.equal(await page.getByRole('checkbox', { name: 'Head (Gauze)' }).isChecked(), true);
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        await page.getByRole('button', { name: 'Simpan', exact: true }).click();
        try {
            await page.getByRole('combobox', { name: 'Jenis Layanan' }).getByText('Pilih layanan').waitFor();
        } catch (error) {
            console.error((await page.getByRole('heading', { name:'Medical Services' }).locator('..').locator('..').innerText()).slice(-3000));
            throw error;
        }
        assert.equal(await page.evaluate(() => Object.keys(localStorage).some(key => key.startsWith('medical-services-draft:'))), false);
        await page.reload();
        assert.equal(await page.getByLabel('Jenis Layanan').innerText(), 'Pilih layanan');
        assert.deepEqual(errors, []);
        console.log('Service draft restore, responsive layout and successful save cleanup passed.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
