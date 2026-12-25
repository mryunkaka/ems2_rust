// Verify the shared pharmacy confirmation flow with simulated presence responses.
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        const base = process.env.EMS2_RUST_URL || 'http://127.0.0.1:8082';
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.EMS2_QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.EMS2_QA_PIN);
        await page.getByRole('button', { name: /sign in/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.route('**/dashboard/heartbeat', route => route.fulfill({ json: { status: 'online' } }));
        let notification = { status: 'online', has_notif: true, message: 'Konfirmasi jaga' };
        let timing = { active: false };
        let deadlineCalls = 0;
        await page.route('**/actions/check_farmasi_notif.php', route => route.fulfill({ json: notification }));
        await page.route('**/actions/get_farmasi_deadline.php', route => {
            deadlineCalls++;
            return route.fulfill({ json: timing });
        });
        const firstDeadline = page.waitForResponse(response => response.url().endsWith('/actions/get_farmasi_deadline.php'));
        await page.goto(base + '/dashboard/leave-requests');
        await page.getByRole('heading', { name: 'Leave & Resign Requests' }).waitFor();
        await firstDeadline;
        assert.equal(await page.getByRole('dialog', { name: 'Konfirmasi Status Farmasi' }).count(), 0);
        timing = { active: true, remaining: 60 };
        const response = page.waitForResponse(r => r.url().endsWith('/actions/get_farmasi_deadline.php'));
        await page.reload();
        await response;
        await page.getByRole('dialog', { name: 'Konfirmasi Status Farmasi' }).waitFor();
        assert.ok(deadlineCalls >= 2);
        notification = { status: 'offline', has_notif: false };
        const notified = page.waitForResponse(r => r.url().endsWith('/actions/check_farmasi_notif.php'));
        const previous = deadlineCalls;
        await page.goto(base + '/dashboard/leave-requests');
        await notified;
        assert.equal(await page.getByRole('dialog', { name: 'Konfirmasi Status Farmasi' }).count(), 0);
        assert.equal(deadlineCalls, previous);
        console.log('Pharmacy confirmation requires an active deadline; offline skips deadline.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
