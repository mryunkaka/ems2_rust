const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const base = process.env.EMS2_RUST_URL || 'https://roxwoodhospitalime.my.id';
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.EMS2_QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.EMS2_QA_PIN);
        await page.getByRole('button', { name: /sign in/i }).click();
        await page.waitForURL('**/dashboard**');
        const entry = '**/build/assets/app-*.js';
        await page.route(entry, route => route.abort());
        await page.goto(base + '/dashboard/leave-requests');
        await page.locator('#app-recovery').waitFor({ state: 'visible' });
        await page.locator('#app-recovery').getByRole('button', { name: 'Sign out' }).click();
        await page.waitForURL('**/login');
        const session = await (await page.request.get(base + '/auth/check_session.php')).json();
        if (session.valid) throw new Error('Session remains active');
        await page.unroute(entry);
        await page.reload();
        await page.locator('#auth-login-name').waitFor();
        console.log('Blocked frontend entry, recovery logout and login passed.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
