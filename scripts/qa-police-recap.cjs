const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const base = process.env.QA_BASE_URL;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    const name = process.env.QA_FIXTURE_CONTAINER;
    assert.match(name, /^ems2-live-chat-browser-qa-\d+$/);
    const sql = "INSERT INTO police_partnership_records (police_badge_no,action_type,service_date,input_by_name,unit_code) " +
        "VALUES ('QA-P1','Treatment','2026-01-06','QA First','roxwood'),('QA-P2','Treatment','2026-01-06','QA Second','roxwood')";
    execFileSync('docker', ['exec', name, 'psql', '-U', 'qa', '-d', 'qa', '-c', sql]);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext();
        const page = await context.newPage();
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        page.setDefaultTimeout(6000);
        const path = base + '/dashboard/police-partnership/recap';
        await page.goto(path + '?range=custom&from=2026-01-05&to=2026-01-11&unit=roxwood');
        let sequence = 0;
        await page.route('**/recap/*/details?*', async route => {
            const id = ++sequence;
            if (id === 1) await new Promise(resolve => setTimeout(resolve, 900));
            await route.fulfill({ json: [{ id, service_at: '2026-01-06', action_type: 'QA Detail ' + id,
                amount: 1, status: 'pending', badge_file_url: null, badge_file_legacy: false }] });
        });
        const detail = page.getByRole('button', { name: 'Detail', exact: true });
        const first = page.waitForRequest(r => r.url().includes('/details?'));
        await detail.first().click();
        await first;
        await page.getByRole('button', { name: 'Tutup', exact: true }).first().click();
        await detail.nth(1).click();
        await page.getByText('QA Detail 2').waitFor();
        await page.waitForTimeout(1000);
        assert.ok(await page.getByText('QA Detail 2').isVisible());
        await page.keyboard.press('Escape');
        console.log('Police detail order OK');
        await page.route('**/police-partnership/users?*', async route => {
            const q = new URL(route.request().url()).searchParams.get('q');
            if (q === 'Old') await new Promise(resolve => setTimeout(resolve, 600));
            await route.fulfill({ json: [{ id: 10, full_name: q + ' Recipient', role: 'Staff' }] });
        });
        await page.getByRole('button', { name: 'Bayar', exact: true }).first().click();
        const method = page.getByLabel('Metode Pembayaran');
        await method.selectOption('titip');
        const input = page.getByLabel('Titip ke Siapa');
        const pending = page.waitForRequest(r => r.url().includes('q=Old'));
        await input.fill('Old');
        await pending;
        await input.fill('New');
        await page.getByText('New Recipient').waitFor();
        await page.waitForTimeout(750);
        assert.equal(await page.getByText('Old Recipient').count(), 0);
        await page.getByText('New Recipient').click();
        await method.selectOption('direct');
        await page.route('**/recap/payment', route => route.abort());
        const sent = page.waitForRequest(r => r.url().endsWith('/recap/payment'));
        await page.getByRole('button', { name: 'Proses Pembayaran' }).click();
        const data = (await sent).postDataJSON();
        assert.equal(data.pay_method, 'direct');
        assert.equal(data.titip_user_id, null);
        console.log('Police recipient and direct payment OK');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error.name, error.stack?.split('\n').find(s => s.includes('qa-police-recap.cjs'))); process.exitCode = 1; });
