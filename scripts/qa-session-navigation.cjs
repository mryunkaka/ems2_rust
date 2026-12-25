const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM_PATH,
        headless: true,
        args: ['--no-sandbox'],
    });
    try {
        const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
        const errors = [];
        let pushRemoved = 0;
        await page.route('**/notifications/push-subscription/remove', async route => {
            if (route.request().headers()['accept'] !== 'application/json') throw new Error('Missing JSON response negotiation');
            pushRemoved++;
            await route.fulfill({ json: { removed: true } });
        });
        await page.addInitScript(() => {
            if (!navigator.serviceWorker) return;
            navigator.serviceWorker.getRegistration = async () => ({
                pushManager: { getSubscription: async () => ({
                    endpoint: 'https://fcm.googleapis.com/qa-browser',
                    unsubscribe: async () => { sessionStorage.setItem('qa-push-unsubscribed', 'yes'); return true; },
                }) },
            });
        });
        page.on('pageerror', error => errors.push(error.message));
        page.setDefaultTimeout(20000);
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login', { waitUntil: 'domcontentloaded' });
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.goto(base + '/dashboard/leave-requests', { waitUntil: 'domcontentloaded' });
        await page.getByRole('heading', { name: 'Leave & Resign Requests' }).waitFor();
        await page.locator('#search').click();
        const search = page.getByRole('textbox', { name: 'Search' });
        await search.fill('no-such-menu-xyz');
        await page.getByRole('status').filter({ hasText: 'No matching menus.' }).waitFor();
        await search.fill('Pharmacy Summary');
        await page.getByRole('navigation', { name: 'Search results' }).getByRole('link', { name: /Pharmacy Summary/ }).click();
        await page.waitForURL('**/dashboard/pharmacy-summary');
        await page.locator('#search').click();
        await page.getByRole('textbox', { name: 'Search' }).fill('Rekap Rekam Medis');
        await page.getByRole('navigation', { name: 'Search results' }).getByRole('link', { name: /Medical Records/ }).click();
        await page.waitForURL('**/dashboard/medical-records');
        await page.getByRole('heading', { name: 'Medical Records', exact: true }).waitFor();
        await page.goto(base + '/dashboard/medical-records/create', { waitUntil: 'domcontentloaded' });
        await page.getByRole('heading', { name: 'Create Medical Record' }).waitFor();
        await page.getByRole('heading', { name: 'Document Upload' }).waitFor();
        await page.goto(base + '/dashboard/leave-requests', { waitUntil: 'domcontentloaded' });
        await page.getByRole('heading', { name: 'Leave & Resign Requests' }).waitFor();
        await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
        await page.locator('[data-slot="sidebar"][data-state="collapsed"]').first().waitFor();
        const collapsedMenus = page.locator('[data-slot="dropdown-menu-trigger"]');
        const menuCount = await collapsedMenus.count();
        if (!menuCount) throw new Error('No collapsed navigation menus found');
        for (let index = 0; index < menuCount; index++) {
            await collapsedMenus.nth(index).click();
            await page.locator('[data-slot="dropdown-menu-content"]').waitFor();
            await page.keyboard.press('Escape');
            await page.locator('[data-slot="dropdown-menu-content"]').waitFor({ state: 'hidden' });
        }
        await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
        await page.setViewportSize({ width: 375, height: 850 });
        await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
        await page.getByLabel('Account menu').click();
        await page.getByRole('button', { name: 'Sign Out', exact: true }).waitFor();
        let logoutAttempts = 0;
        await page.route('**/auth/logout.php', async route => {
            if (route.request().method() !== 'POST') return route.continue();
            logoutAttempts++;
            if (logoutAttempts === 1) return route.fulfill({ status: 503, body: 'Unavailable' });
            if (logoutAttempts === 2) return route.fulfill({ status: 419, body: 'Expired' });
            return route.continue();
        });
        await page.getByRole('button', { name: 'Sign Out', exact: true }).click();
        await page.getByRole('alert').filter({ hasText: 'Tidak dapat keluar' }).waitFor();
        await page.getByRole('button', { name: 'Sign Out', exact: true }).click();
        await page.waitForURL('**/login', { timeout: 20000 });
        await page.locator('#auth-login-name').waitFor();
        if (logoutAttempts !== 3) throw new Error('Logout did not retry with a fresh CSRF token');
        await page.unroute('**/auth/logout.php');
        if (pushRemoved !== 1 || await page.evaluate(() => sessionStorage.getItem('qa-push-unsubscribed')) !== 'yes') {
            throw new Error('Push subscription was not removed and unsubscribed before logout');
        }
        const valid = await page.evaluate(async () => (await (await fetch('/auth/check_session.php')).json()).valid);
        if (valid) throw new Error('Session remains valid after sign out');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.setViewportSize({ width: 1440, height: 900 });
        await page.getByLabel('Account menu').click();
        await page.getByRole('button', { name: 'Sign Out', exact: true }).waitFor();
        await page.getByRole('button', { name: 'Sign Out', exact: true }).click();
        await page.waitForURL('**/login');
        await page.locator('#auth-login-name').waitFor();
        if (await page.evaluate(async () => (await (await fetch('/auth/check_session.php')).json()).valid)) {
            throw new Error('Direct sign out did not invalidate the session');
        }
        await page.goto(base + '/dashboard/leave-requests', { waitUntil: 'domcontentloaded' });
        await page.waitForURL('**/login');
        await page.locator('#auth-login-name').waitFor();
        if (errors.length) throw new Error('Browser errors: ' + errors.join('; ').slice(0, 400));
        console.log(`Leave page, ${menuCount} collapsed menus, mobile account menu, sign out and protected redirect passed.`);
    } finally {
        await browser.close();
    }
}

main().catch(error => { console.error(error.message); process.exitCode = 1; });
