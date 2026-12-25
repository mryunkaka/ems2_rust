const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const base = process.env.QA_BASE_URL;
    if (!base || !process.env.QA_NAME || !process.env.QA_PIN) throw new Error('Isolated QA URL and credentials required');
    const origin = new URL(base).origin;
    const inventory = fs.readFileSync(path.join(__dirname, '..', 'MIGRATION_STATUS.md'), 'utf8');
    const routes = new Set(['/dashboard']);
    for (const line of inventory.split('\n')) {
        if (!line.startsWith('| `/dashboard/')) continue;
        const target = line.split('|')[3]?.match(/\/dashboard(?:\/[a-zA-Z0-9_/-]+)?/);
        if (target) routes.add(target[0].replace(/\/$/, ''));
    }
    // Include legacy pages whose targets are documented outside the sidebar table.
    const legacy = fs.readFileSync(path.join(__dirname, '..', 'src/http/handlers/legacy_dashboard.rs'), 'utf8').split('];', 1)[0];
    for (const match of legacy.matchAll(/\(\s*"\/dashboard\/[^"]+\.php"\s*,\s*"(\/dashboard[^"]*)"\s*,?\s*\)/g)) {
        routes.add(match[1].replace(/\/$/, ''));
    }
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const links = new Map();
    const failures = [];
    try {
        await page.goto(base + '/login', { waitUntil: 'domcontentloaded' });
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        for (const route of routes) {
            try {
                const response = await page.goto(base + route, { waitUntil: 'domcontentloaded', timeout: 20000 });
                if (response?.status() === 403) continue;
                if (!response?.ok() || new URL(page.url()).pathname === '/login') {
                    failures.push({ route, status: response?.status(), issue: 'page unavailable' });
                    continue;
                }
                await page.locator('#app').waitFor({ state: 'attached', timeout: 6000 });
                await page.waitForFunction(() => !!document.querySelector('#app')?.textContent?.trim(), null, { timeout: 6000 });
                const hrefs = await page.locator('a[href]').evaluateAll(anchors => anchors
                    .filter(a => a.getClientRects().length && getComputedStyle(a).visibility !== 'hidden')
                    .map(a => a.href));
                for (const href of hrefs) {
                    const url = new URL(href);
                    if (url.origin !== origin || !url.pathname.startsWith('/dashboard/')) continue;
                    // Export creates a persistent backup even on a GET request.
                    if (['/dashboard/database-tools/export', '/dashboard/database-tools/export-sql'].includes(url.pathname)) continue;
                    url.hash = '';
                    const key = url.pathname + url.search;
                    if (!links.has(key)) links.set(key, route);
                }
            } catch (error) {
                failures.push({ route, issue: error.message.slice(0, 120) });
            }
        }
        const pending = [...links.entries()];
        let cursor = 0;
        await Promise.all(Array.from({ length: 8 }, async () => {
            while (cursor < pending.length) {
                const [href, source] = pending[cursor++];
                try {
                    const response = await page.request.get(base + href, { maxRedirects: 0, timeout: 15000 });
                    if (response.status() >= 400) failures.push({ source, href: href.split('?')[0], status: response.status() });
                    await response.dispose();
                } catch (error) {
                    failures.push({ source, href: href.split('?')[0], issue: error.message.slice(0, 120) });
                }
            }
        }));
        console.log(JSON.stringify({ pages: routes.size, links: links.size, failures }, null, 2));
        if (failures.length) process.exitCode = 1;
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
