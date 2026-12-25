// Read-only authenticated rendering checks for documented migration routes.
const fs = require('node:fs');
const path = require('node:path');
function failedCheck(result) {
    if (result.failure || result.errors?.length) return true;
    if (result.expectDenied) return result.status !== 403;
    return result.status !== 200 || !result.rendered || result.path === '/login' || !!result.overflow;
}

module.exports = { failedCheck, main };

async function main() {
    if (!process.env.QA_NAME || !process.env.QA_PIN) throw new Error('QA_NAME and QA_PIN are required');
    const root = path.resolve(__dirname, '..');
    const inventory = fs.readFileSync(path.join(root, 'MIGRATION_STATUS.md'), 'utf8');
    const routes = new Set(['/dashboard']);
    for (const line of inventory.split('\n')) {
        if (!line.startsWith('| `/dashboard/')) continue;
        const parts = line.split('|');
        const target = parts[3]?.match(/\/dashboard(?:\/[a-zA-Z0-9_/-]+)?/);
        if (target) routes.add(target[0].replace(/\/$/, ''));
    }
    // Include legacy pages whose targets are documented outside the sidebar table.
    const legacy = fs.readFileSync(path.join(root, 'src/http/handlers/legacy_dashboard.rs'), 'utf8').split('];', 1)[0];
    for (const match of legacy.matchAll(/\(\s*"\/dashboard\/[^"]+\.php"\s*,\s*"(\/dashboard[^"]*)"\s*,?\s*\)/g)) {
        routes.add(match[1].replace(/\/$/, ''));
    }
    const expectedDenied = new Set((process.env.QA_EXPECTED_DENIED || '').split(',').filter(Boolean));
    for (const route of expectedDenied) {
        if (!routes.has(route)) throw new Error('Unknown restricted route: ' + route);
    }
    const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');
    const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM_PATH || undefined,
        headless: true, args: ['--no-sandbox'],
    });
    const base = process.env.QA_BASE_URL || 'https://roxwoodhospitalime.my.id';
    const widths = (process.env.QA_WIDTHS || '1440').split(',').map(Number);
    if (widths.some(width => !Number.isInteger(width) || width < 320 || width > 3840))
        throw new Error('QA_WIDTHS must contain valid viewport widths');
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message.slice(0, 200)));
    const results = [];
    try {
        await page.goto(base + '/login', { waitUntil: 'domcontentloaded', timeout: 30000 });
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**', { timeout: 30000 });
        page.on('response', response => {
            if (response.status() >= 500 && new URL(response.url()).origin === new URL(base).origin)
                errors.push('HTTP ' + response.status() + ' ' + new URL(response.url()).pathname);
        });
        for (const width of widths) {
          if (process.env.QA_SCREEN_DIR) await page.emulateMedia({colorScheme: width === 768 || width === 1440 ? "dark" : "light"});
          await page.setViewportSize({ width, height: ({375:812,768:1024,1366:768,1920:1080})[width] ?? 900 });
          for (const route of routes) {
            if (process.env.QA_PROGRESS === '1' && results.length % 20 === 0)
                console.log(JSON.stringify({ progress: results.length, width, route }));
            errors.length = 0;
            try {
                const response = await page.goto(base + route, { waitUntil: 'domcontentloaded', timeout: 20000 });
                if (response?.status() === 200) {
                    await page.waitForFunction(() => document.querySelector('#app')?.children.length > 0 ||
                        document.querySelector('[data-page]')?.children.length > 0, null, { timeout: 6000 }).catch(() => {});
                }
                await page.waitForTimeout(350);
                if (process.env.QA_SCREEN_DIR && /^http:\/\/127\.0\.0\.1:/.test(base))
                    await page.screenshot({ path: process.env.QA_SCREEN_DIR + "/" + width + route.replaceAll("/", "-") + ".jpg", animations: "disabled" });
                const state = await page.evaluate(() => ({
                    path: location.pathname,
                    rendered: (document.querySelector('#app')?.innerText || '').trim().length > 30,
                    overflow: document.documentElement.scrollWidth > innerWidth + 2,
                }));
                if (process.env.QA_EXPECT_OCR_UNAVAILABLE === '1' && /^http:\/\/127\.0\.0\.1:/.test(base)
                    && route === '/dashboard/identity-scanner') {
                    await page.getByRole('status').filter({hasText:'Konfigurasi layanan OCR belum tersedia.'}).waitFor();
                    await page.getByRole('button', {name:'Periksa lagi'}).waitFor();
                    const index = errors.indexOf('HTTP 503 /dashboard/identity_test.php');
                    if (index < 0) throw new Error('Expected OCR preflight 503 in isolated fixture');
                    errors.splice(index, 1);
                }
                const result = { route, width, status: response?.status(), ...state, errors: [...errors],
                    expectDenied: expectedDenied.has(route),
                    expectedDenied: response?.status() === 403 && expectedDenied.has(route) };
                results.push(result);
                if (failedCheck(result))
                    console.log(JSON.stringify(result));
            } catch (error) {
                const result = { route, width, failure: error.message.slice(0, 200) };
                results.push(result);
                console.log(JSON.stringify(result));
            } finally {
                if (process.env.QA_REPORT_PATH)
                    fs.writeFileSync(process.env.QA_REPORT_PATH, JSON.stringify(results, null, 2));
            }
          }
        }
        if (process.env.QA_MEDICAL_NAME && process.env.QA_MEDICAL_PIN) {
            const medical = await browser.newPage({ viewport: { width: widths[0], height: 900 } });
            const medicalErrors = [];
            medical.on('pageerror', error => medicalErrors.push(error.message.slice(0, 200)));
            try {
                await medical.goto(base + '/login', { waitUntil: 'domcontentloaded' });
                await medical.locator('#auth-login-name').fill(process.env.QA_MEDICAL_NAME);
                await medical.locator('#auth-login-pin').fill(process.env.QA_MEDICAL_PIN);
                await medical.getByRole('button', { name: /sign in|masuk/i }).click();
                await medical.waitForURL('**/dashboard**');
                const response = await medical.goto(base + '/dashboard/reduction-requests', { waitUntil: 'domcontentloaded' });
                await medical.getByRole('heading', { name: 'Point Reduction Requests' }).waitFor();
                const state = await medical.evaluate(() => ({
                    path: location.pathname,
                    rendered: (document.querySelector('#app')?.innerText || '').trim().length > 30,
                    overflow: document.documentElement.scrollWidth > innerWidth + 2,
                }));
                results.push({ route: '/dashboard/reduction-requests', role: 'Medis', width: widths[0],
                    status: response?.status(), ...state, errors: medicalErrors, expectedDenied: false });
                await medical.getByLabel('Jenis Kegiatan').click();
                await medical.getByRole('option', { name: /Kegiatan sosial/i }).click();
                await medical.getByLabel('Tanggal Kegiatan').fill('2026-12-20');
                await medical.getByLabel('Bukti / Catatan Kegiatan').fill('Browser QA reduction submission');
                await medical.getByRole('button', { name: 'Kirim Pengajuan' }).click();
                await medical.getByText('Browser QA reduction submission', { exact: true }).waitFor();
                if (medicalErrors.length) throw new Error('Medical submission produced a JavaScript error');
            } finally { await medical.close(); }
        }
        if (process.env.QA_LEGACY_LOGIN_FLOW === '1') {
            const legacy = await browser.newPage();
            try {
                await legacy.goto(base + '/login', { waitUntil: 'domcontentloaded' });
                const destination = await legacy.evaluate(async ({ name, pin }) => {
                    const csrf = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN='))?.split('=').slice(1).join('=');
                    if (!csrf) throw new Error('Missing CSRF cookie');
                    const response = await fetch('/auth/login_process.php', {
                        method: 'POST',
                        headers: { 'X-XSRF-TOKEN': decodeURIComponent(csrf), 'X-Requested-With': 'XMLHttpRequest' },
                        body: new URLSearchParams({ full_name: name, pin }),
                    });
                    return response.url;
                }, { name: process.env.QA_NAME, pin: process.env.QA_PIN });
                if (new URL(destination).searchParams.get('confirm') !== '1') throw new Error('Legacy confirmation was not requested');
                await legacy.goto(destination, { waitUntil: 'domcontentloaded' });
                await legacy.getByRole('dialog', { name: 'Confirm device sign-in' }).waitFor();
                await legacy.getByRole('button', { name: 'Lanjutkan', exact: true }).click();
                await legacy.waitForURL('**/dashboard**');
                const previousValid = await page.evaluate(async () =>
                    (await (await fetch('/auth/check_session.php')).json()).valid);
                if (previousValid) throw new Error('Previous device remained authenticated');
                results.push({ route: '/auth/login_process.php', role: 'legacy confirmation',
                    width: widths[0], status: 200, rendered: true, overflow: false, errors: [], expectedDenied: false });
            } finally { await legacy.close(); }
        }
    } finally { await browser.close(); }
    const failed = results.filter(failedCheck);
    console.log(JSON.stringify({ checked: results.length, expectedDenied: results.filter(r => r.expectedDenied).length, flagged: failed.length }));
    if (process.env.QA_REPORT_PATH) fs.writeFileSync(process.env.QA_REPORT_PATH, JSON.stringify(results, null, 2));
    if (failed.length) process.exitCode = 1;
}
if (require.main === module) main().catch(error => { console.error(error.message); process.exitCode = 1; });
