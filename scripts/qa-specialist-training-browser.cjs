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
        await page.locator('#auth-login-name').fill('QA Training Manager');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(base + '/dashboard/specialist-training');
        const table = page.getByRole('table');
        try { await table.waitFor({ timeout: 10000 }); } catch (error) {
            console.error('Page:', page.url(), (await page.locator('body').innerText()).slice(0, 1200), errors);
            throw error;
        }
        assert.equal(await table.locator('tbody tr').count(), 10);
        await page.getByRole('button', { name: 'Berikutnya' }).click();
        assert.equal(await table.locator('tbody tr').count(), 2);
        const pageSize = page.getByRole('combobox', {name:'Jumlah baris per halaman'});
        await pageSize.click();
        await page.getByRole('option', {name:'25', exact:true}).click();
        assert.equal(await table.locator('tbody tr').count(), 12);
        assert.ok(await page.getByRole('button', {name:'Sebelumnya'}).isDisabled());
        await pageSize.click();
        await page.getByRole('option', {name:'10', exact:true}).click();
        assert.equal(await table.locator('tbody tr').count(), 10);
        await page.getByLabel('Cari pelatihan').fill('QA Training 12');
        assert.equal(await table.locator('tbody tr').count(), 1);
        await table.getByRole('button', { name: /Kode/ }).click();
        assert.equal(await table.getByRole('columnheader', { name: /Kode/ }).getAttribute('aria-sort'), 'ascending');
        const picker = page.getByPlaceholder('Ketik nama tenaga medis');
        await picker.fill('QA Training Staff');
        await page.getByText('QA Training Staff · paramedic').click();
        assert.match(await picker.inputValue(), /QA Training Staff/);
        await picker.fill('QA Training Staff');
        await picker.press('Escape');
        assert.equal(await page.getByRole('button', { name: 'Simpan Pelatihan' }).isDisabled(), true);
        await picker.fill('QA Training Staff');
        await picker.click();
        await page.getByText('QA Training Staff · paramedic').waitFor();
        await picker.press('ArrowDown');
        await picker.press('Enter');
        assert.match(await picker.inputValue(), /#\d+/);
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        await page.goto(base + '/dashboard/specialist-authorizations');
        const authorityPicker = page.getByPlaceholder('Ketik nama tenaga medis');
        await authorityPicker.fill('QA Training Staff');
        await page.getByText(/QA Training Staff · #/).click();
        assert.match(await authorityPicker.inputValue(), /QA Training Staff/);
        await authorityPicker.fill('QA Training Manager');
        await authorityPicker.press('Escape');
        assert.equal(await page.getByRole('button', { name: 'Simpan Otorisasi' }).isDisabled(), true);
        await authorityPicker.click();
        await page.getByText(/QA Training Manager · #/).waitFor();
        await authorityPicker.press('ArrowDown');
        await authorityPicker.press('Enter');
        assert.match(await authorityPicker.inputValue(), /QA Training Manager/);
        await page.getByLabel('Spesialisasi').fill('QA Specialty');
        await page.getByLabel('Tanggal Efektif').fill('2026-12-20');
        await page.getByLabel('Privilege Scope').fill('QA Scope');
        await page.getByRole('button', { name: 'Simpan Otorisasi' }).click();
        await page.getByRole('cell', { name: 'QA Specialty' }).waitFor();
        assert.deepEqual(errors, []);
        console.log('Specialist training search, sorting, pagination, picker and responsive layout passed.');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
