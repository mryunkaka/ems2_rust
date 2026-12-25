const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');
const image = { name: 'identity.png', mimeType: 'image/png',
    buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAIAAAD8GO2jAAAAKUlEQVR4nO3NMQEAAAjDMMC/52ECvlRA00nqs3m9AwAAAAAAAAAAgMMWx/EDPS4YA2MAAAAASUVORK5CYII=', 'base64') };

async function main() {
    const base = process.env.QA_BASE_URL;
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        for (const width of [375, 768, 1440]) {
            const context = await browser.newContext({ viewport: { width, height: 900 } });
            const page = await context.newPage();
            const errors = [];
            page.on('pageerror', error => errors.push(error.message));
            await page.goto(base + '/login');
            await page.locator('#auth-login-name').fill(process.env.QA_NAME);
            await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
            await page.getByRole('button', { name: 'Sign in', exact: true }).click();
            await page.waitForURL('**/dashboard**');
            let available = true;
            await page.route('**/dashboard/identity_test.php', route => route.fulfill({
                status: available ? 200 : 503, json: { ok: available }
            }));
            await page.route('**/dashboard/pharmacy-summary/identity-ocr', route => route.fulfill({
                json: { citizen_id: 'QA123456', first_name: 'Noval', last_name: 'Putra', dob: '2005-06-11', sex: 'M' }
            }));
            await page.route('**/dashboard/identity-scanner/QA123456', route => route.fulfill({
                json: { id: 123, citizen_id: 'QA123456', first_name: 'Noval', last_name: 'Putra',
                    dob: '2005-06-11', sex: 'M', nationality: 'Indonesia', versions: [] }
            }));
            await page.goto(base + '/dashboard/identity-scanner');
            await page.getByText('Layanan OCR siap digunakan.').waitFor();
            await page.getByLabel('Foto identitas', { exact: true }).setInputFiles(image);
            await page.getByAltText('Pratinjau foto identitas').waitFor();
            await page.getByText('Data tersimpan digunakan. Tidak ada versi baru yang dibuat.').waitFor();
            assert.equal(await page.getByLabel('Nama depan').inputValue(), 'Noval');
            assert.equal(await page.getByLabel('Tanggal lahir').inputValue(), '2005-06-11');
            await page.getByLabel('Nama depan').fill('Changed');
            await page.getByText('Citizen ID sama, nama berbeda.', { exact: false }).waitFor();
            await page.getByRole('button', { name: 'Reset scan' }).click();
            assert.equal(await page.getByLabel('Citizen ID').inputValue(), '');
            assert.equal((await page.getByRole('combobox', {name:'Alasan perubahan'}).innerText()).trim(), 'Daftar Baru');
            assert.equal(await page.getByAltText('Pratinjau foto identitas').count(), 0);
            available = false;
            await page.reload();
            await page.getByText('Layanan OCR belum tersedia.', { exact: false }).waitFor();
            assert.ok(await page.getByRole('button', { name: 'Pindai identitas' }).isDisabled());
            await page.getByLabel('Foto identitas', { exact: true }).setInputFiles(image);
            await page.getByLabel('Citizen ID').fill('QA' + width + 'ABC');
            await page.getByLabel('Nama depan').fill('Identity');
            await page.getByLabel('Nama belakang').fill('QA');
            await page.getByRole('combobox', {name:'Alasan perubahan'}).click();
            await page.getByRole('option', {name:'Custom (Isi Manual)'}).click();
            await page.getByLabel('Alasan custom').fill('Koreksi data QA');
            await page.getByRole('button', { name: 'Simpan identitas' }).click();
            await page.getByText('Identitas berhasil disimpan.').waitFor();
            assert.deepEqual(errors, []);
            const account = page.getByLabel(/^Account menu:/);
            if (!(await account.isVisible())) await page.getByRole('button', { name: /Toggle Sidebar/i }).first().click();
            await account.click();
            await page.getByRole('button', { name: 'Sign Out', exact: true }).click();
            await page.waitForURL('**/login');
            await context.close();
            console.log('Identity scanner UI OK at', width);
        }
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
