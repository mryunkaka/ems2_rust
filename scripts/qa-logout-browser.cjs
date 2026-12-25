const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
const base = process.env.QA_BASE_URL;

(async () => {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        for (const viewport of [{ width: 1280, height: 800 }, { width: 390, height: 844 }, { width: 768, height: 900 }]) {
            const context = await browser.newContext({ viewport });
            const page = await context.newPage();
            const errors = [];
            page.on('pageerror', error => errors.push(error.message));
            await page.goto(base + '/login');
            await page.getByLabel('Nama Lengkap').fill('Logout Browser QA');
            await page.getByLabel('PIN', { exact: true }).fill('1234');
            await page.getByRole('button', { name: 'Sign in', exact: true }).click();
            await page.waitForURL('**/dashboard**');
            await page.goto(base + '/dashboard/leave-requests');
            await page.getByRole('heading', { name: 'Leave & Resign Requests' }).waitFor();
            const account = page.getByLabel(/^Account menu:/);
            if (!await account.isVisible()) await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
            await account.click();
            const signOut = page.getByRole('button', { name: 'Sign Out', exact: true });
            let attempts = 0;
            await page.route('**/auth/logout.php', async route => {
                if (route.request().method() !== 'POST') return route.continue();
                attempts++;
                if (attempts === 1) return route.fulfill({ status: 503 });
                if (attempts === 2) return route.fulfill({ status: 419 });
                return route.continue();
            });
            await signOut.click();
            await page.getByRole('alert').filter({ hasText: 'Logout belum berhasil' }).waitFor();
            assert.equal(new URL(page.url()).pathname, '/dashboard/leave-requests');
            await signOut.click();
            await page.getByRole('alert').filter({ hasText: 'Logout belum berhasil' }).waitFor();
            assert.equal(new URL(page.url()).pathname, '/dashboard/leave-requests');
            await page.evaluate(() => {
                localStorage.setItem('medical-record-draft:qa', 'synthetic');
                const subscription = {
                    endpoint: 'https://fcm.googleapis.com/qa-synthetic',
                    async unsubscribe() { sessionStorage.setItem('qa-unsubscribed', 'yes'); return true; },
                };
                Object.defineProperty(navigator, 'serviceWorker', { configurable: true, value: {
                    getRegistration: async () => ({ pushManager: { getSubscription: async () => subscription } }),
                } });
            });
            let removals = 0;
            await page.route('**/notifications/push-subscription/remove', route => {
                removals++;
                if (viewport.width === 768) return;
                return viewport.width === 390 ? route.fulfill({ status: 503 }) : route.continue();
            });
            await signOut.click();
            await page.waitForURL('**/login', { timeout: 6500 });
            await page.getByRole('button', { name: 'Sign in', exact: true }).waitFor();
            assert.equal(attempts, 3);
            assert.equal(removals, 1);
            assert.equal(await page.evaluate(() => sessionStorage.getItem('qa-unsubscribed')), 'yes');
            assert.equal(await page.evaluate(() => localStorage.getItem('medical-record-draft:qa')), null);
            const session = await (await page.request.get(base + '/auth/check_session.php')).json();
            assert.equal(session.valid, false);
            await page.goto(base + '/dashboard/leave-requests');
            assert.equal(new URL(page.url()).pathname, '/login');
            assert.deepEqual(errors, []);
            await context.close();
        }
        console.log('Logout browser QA passed at 1280/390/768, including 503, 419, stalled push removal and protected routes.');
    } finally {
        await browser.close();
    }
})().catch(error => { console.error(error); process.exitCode = 1; });
