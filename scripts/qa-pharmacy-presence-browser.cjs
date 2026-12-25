const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
async function checkDutyDisplay(context) {
    const tab = await context.newPage();
    const id = execFileSync('docker', ['exec', process.env.QA_PG_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-Atc',
        "SELECT id FROM user_rh WHERE full_name='QA Presence User'"], { encoding: 'utf8' }).trim();
    let seconds = {};
    await tab.route('**/duty?*', route => route.fulfill({ json: { success: true, seconds } }));
    const period = 'unit=alta&range=custom&from=2026-02-02&to=2026-02-06';
    for (const [path, label] of [['pharmacy-billing-audit', '0 jam 03 menit'], ['salaries', '0 jam 3 mnt']]) {
        const url = process.env.QA_BASE_URL + '/dashboard/' + path + '?' + period + (path === 'salaries' ? '&view=local' : '');
        const row = tab.getByRole('row').filter({ hasText: 'QA Duty Medic' }).first();
        for (const [value, expected] of [[{}, 'Tidak tersedia'], [{ [id]: 180 }, label]]) {
            seconds = value;
            await tab.goto(url);
            await row.getByText(expected, { exact: true }).waitFor({ timeout: 7000 });
        }
    }
    await tab.close();
    console.log('Duty display passed for Alta audit and payroll.');
}

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext({ viewport: { width: 375, height: 900 } });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Presence User');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.goto(process.env.QA_BASE_URL + '/dashboard/pharmacy-summary');
        const appreciation = page.getByRole('dialog').filter({ hasText: 'Apresiasi Hari Ini' });
        if (await appreciation.isVisible()) await appreciation.getByRole('button', { name: /tutup/i }).click();
        try {
            await page.getByRole('button', { name: 'Online · Akhiri sesi' }).waitFor({ timeout: 10000 });
        } catch (error) {
            console.error('URL', page.url(), 'errors', errors, 'dialogs', await page.getByRole('dialog').allTextContents(), 'buttons',
                await page.getByRole('button').allTextContents().then(xs => xs.filter(x => /online|offline|sesi/i.test(x))));
            console.error('presence', await page.evaluate(async () => {
                const r = await fetch('/dashboard/pharmacy-summary/presence?unit=roxwood');
                const d = await r.json(); return { status: r.status, current_status: d.current_status };
            }));
            throw error;
        }
        const buyer = page.locator('input[name="pharmacy-citizen-id"]');
        await buyer.fill('qa nama');
        assert.equal(await buyer.inputValue(), 'QA NAMA');
        await buyer.fill('alpha- q.a');
        await page.getByRole('button', { name: 'Gunakan Citizen ID ALPHAQA' }).click({ timeout: 5000 });
        assert.equal(await buyer.inputValue(), 'ALPHAQA');
        await page.getByText('QA Letters', { exact: true }).waitFor({ timeout: 5000 });
        await buyer.fill('format- qa.9');
        assert.equal(await buyer.inputValue(), 'FORMATQA9');
        await page.getByRole('option', { name: /FORMATQA9/ }).click({ timeout: 5000 });
        await page.getByText(/sudah memiliki transaksi hari ini/i).first().waitFor({ timeout: 5000 });
        await page.getByRole('button', { name: /^Edit transaksi / }).first().click({ timeout: 10000 });
        const editor = page.getByRole('dialog').filter({ hasText: 'Perbarui Transaksi Farmasi' });
        const citizen = editor.getByLabel('Citizen ID Konsumen');
        assert.equal(await citizen.inputValue({ timeout: 5000 }), 'FORMATQA9');
        await citizen.fill('edit-qa.9');
        assert.equal(await citizen.inputValue(), 'EDITQA9');
        await editor.getByPlaceholder('Jelaskan alasan perubahan transaksi').fill('QA normalisasi Citizen ID');
        await editor.getByRole('button', { name: 'Simpan Perubahan' }).click();
        await editor.waitFor({ state: 'hidden', timeout: 10000 });
        const saved = execFileSync('docker', ['exec', process.env.QA_PG_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-Atc',
            "SELECT consumer_name FROM sales WHERE medic_name='QA Presence User'"], { encoding: 'utf8' }).trim();
        assert.equal(saved, 'EDITQA9');
        console.log('Pharmacy editor normalized the historical ID and saved the edited ID.');
        execFileSync('docker', ['exec', '-i', process.env.QA_PG_CONTAINER, 'psql', '-q', '-U', 'qa', '-d', 'qa', '-v', 'ON_ERROR_STOP=1'], {
            input: "UPDATE user_farmasi_status SET last_activity_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '10 minutes', auto_offline_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 second';",
        });
        await page.getByRole('button', { name: 'Offline · Mulai sesi' }).waitFor({ timeout: 15000 });
        const status = execFileSync('docker', ['exec', process.env.QA_PG_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-Atc',
            "SELECT status FROM user_farmasi_status;"], { encoding: 'utf8' }).trim();
        assert.equal(status, 'offline');
        await page.getByRole('navigation', { name: 'Unit', exact: true }).getByText('Alta').click({ timeout: 5000 });
        await page.getByText(/Anda sedang melihat unit lain/).waitFor({ timeout: 5000 });
        assert.equal(await buyer.isDisabled(), true);
        const buyers = () => page.evaluate(async () => {
            const result = await fetch('/dashboard/pharmacy-summary/buyers?query=EDITQA');
            if (!result.ok) throw new Error('Buyer lookup failed');
            return (await result.json()).map(row => row.citizen_id);
        });
        assert.deepEqual(await buyers(), []);
        await checkDutyDisplay(page.context());
        execFileSync('docker', ['exec', process.env.QA_PG_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-v', 'ON_ERROR_STOP=1', '-c',
            "UPDATE user_rh SET can_view_all_units=0 WHERE full_name='QA Presence User'"]);
        assert.deepEqual(await buyers(), ['EDITQA9']);
        await page.reload();
        await buyer.waitFor({ timeout: 10000 });
        assert.equal(await buyer.isEnabled(), true);
        assert.equal(await page.getByRole('navigation', { name: 'Unit', exact: true }).count(), 0);
        console.log('Pharmacy unit selection and permission revocation passed.');
        assert.deepEqual(errors, []);
        console.log('Pharmacy presence automatically reflected offline without page reload.');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
