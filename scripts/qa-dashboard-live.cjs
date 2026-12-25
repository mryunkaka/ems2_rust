// Read-only dashboard browser QA. Use a dedicated authorized account.
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const { EMS2_QA_NAME, EMS2_QA_PIN, CHROMIUM_PATH } = process.env;
    const base = process.env.EMS2_RUST_URL || 'https://roxwoodhospitalime.my.id';
    if (!EMS2_QA_NAME || !EMS2_QA_PIN || !CHROMIUM_PATH) throw new Error('QA name, PIN and Chromium path required');
    const browser = await chromium.launch({ executablePath: CHROMIUM_PATH, args: ['--no-sandbox'] });
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('response', response => {
        const url = new URL(response.url());
        if (url.origin === new URL(base).origin && response.status() >= 400) errors.push(response.status() + ' ' + url.pathname);
    });
    try {
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(EMS2_QA_NAME);
        await page.locator('#auth-login-pin').fill(EMS2_QA_PIN);
        await page.getByRole('button', { name: /sign in/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.goto(base + '/dashboard');
        for (const [width, height] of [[1440, 900], [768, 1024], [375, 850]]) {
            await page.setViewportSize({ width, height });
            await page.getByLabel('Ringkasan EMS').waitFor();
            await page.getByRole('region', { name: 'Ranking gaji' }).waitFor();
            const overflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
            if (overflow) errors.push('Horizontal overflow at ' + width);
            console.log('Dashboard viewport', width, overflow ? 'overflow' : 'OK');
        }
        await page.setViewportSize({ width: 1440, height: 900 });
        await page.getByLabel('Account menu').click();
        await page.getByRole('button', { name: 'Sign Out', exact: true }).click();
        await page.waitForURL('**/login');
        await page.locator('#auth-login-name').waitFor();
        if (errors.length) throw new Error(errors.join('; '));
        console.log('Dashboard and logout OK');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
