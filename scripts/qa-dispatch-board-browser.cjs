const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
const { execFileSync } = require('node:child_process');
async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Board Manager');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(process.env.QA_BASE_URL + '/dashboard/dispatcher');
        await page.getByRole('button', { name: 'Ubah Status' }).first().waitFor();
        const available = page.getByText('Tersedia', { exact: true }).first().locator('..');
        assert.match(await available.innerText(), /Tersedia\s*1/);
        await page.getByRole('button', { name: 'Ubah Status' }).first().click();
        const dialog = page.getByRole('dialog');
        await dialog.waitFor();
        assert.equal(await dialog.locator('input[type="checkbox"]:checked').count(), 2);
        await dialog.getByRole('combobox', { name: 'Status' }).click();
        await page.getByRole('option', { name: 'Bantu IGD', exact: true }).click();
        await dialog.getByRole('button', { name: 'Simpan Tugas' }).click();
        await dialog.waitFor({ state: 'hidden' });
        const result = execFileSync('docker', ['exec', process.env.QA_PG_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-Atc',
            "SELECT count(*) FROM dispatcher_assignment_members m JOIN dispatcher_assignments a ON a.id=m.assignment_id WHERE a.status='active' AND a.status_code='bantu_igd'"], { encoding: 'utf8' }).trim();
        assert.equal(result, '2');
        assert.deepEqual(errors, []);
        console.log('Dispatcher team reassignment verified on mobile with PostgreSQL.');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
