// Compare rendered sidebar links with the PHP source for synthetic, isolated accounts.
const fs = require('node:fs');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const base = process.env.QA_BASE_URL;
    if (!base || !/^http:\/\/127\.0\.0\.1:\d+$/.test(base) || !process.env.QA_ROLE_FIXTURES)
        throw new Error('An isolated localhost QA server and fixture file are required');
    const { universe, cases } = JSON.parse(fs.readFileSync(process.env.QA_ROLE_FIXTURES, 'utf8'));
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    const failures = [];
    let routeChecks = 0, deniedChecks = 0;
    const representative = new Set([
        '/dashboard/medical-directory', '/dashboard/pharmacy-summary', '/dashboard/leave-requests',
        '/dashboard/salaries', '/dashboard/candidates', '/dashboard/medical-records',
        '/dashboard/forensic/medical', '/dashboard/secretary/files',
    ]);
    try {
        for (const fixture of cases) {
            const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
            try {
                await context.request.get(base + '/login');
                const token = (await context.cookies()).find(c => c.name === 'XSRF-TOKEN')?.value;
                if (!token) throw new Error('Missing CSRF cookie');
                const loginOptions = {
                    data: { full_name: fixture.name, pin: '1234' },
                    headers: { 'X-XSRF-TOKEN': decodeURIComponent(token), 'X-Requested-With': 'XMLHttpRequest', Accept: 'application/json' },
                    maxRedirects: 0,
                };
                let login = await context.request.post(base + '/login', loginOptions);
                if (login.status() === 429) {
                    const seconds = Math.min(70, Math.max(1, Number(login.headers()['retry-after']) || 61));
                    await new Promise(resolve => setTimeout(resolve, seconds * 1000));
                    login = await context.request.post(base + '/login', loginOptions);
                }
                if (login.status() >= 400) throw new Error('Login HTTP ' + login.status());
                const session = await context.request.get(base + '/auth/check_session.php');
                if (!(await session.json()).valid) throw new Error('Login failed');
                const page = await context.newPage();
                const errors = [];
                page.on('pageerror', error => errors.push(error.message));
                await page.goto(base + '/dashboard/account-settings', { waitUntil: 'domcontentloaded' });
                await page.locator('[data-slot="sidebar-menu-button"]').first().waitFor();
                await page.locator('[data-slot="sidebar-menu-button"][aria-expanded="false"]').evaluateAll(buttons => {
                    for (const button of buttons) button.click();
                });
                await page.waitForTimeout(200);
                const music = page.getByRole('button', { name: 'Live Music', exact: true });
                if (await music.count() !== (fixture.unit === 'alta' ? 0 : 1))
                    throw new Error('Live Music visibility differs from PHP');
                const post = async (path, data) => {
                    const csrf = (await context.cookies()).find(c => c.name === 'XSRF-TOKEN');
                    return context.request.post(base + path, {
                        data, maxRedirects: 0,
                        headers: { 'X-XSRF-TOKEN': decodeURIComponent(csrf.value), Accept: 'application/json' },
                    });
                };
                const musicPath = '/dashboard/shared-music';
                const musicState = async () => (await context.request.get(base + musicPath)).json();
                const control = ['Director', 'Vice Director', 'Programmer Roxwood'].includes(fixture.role);
                if ((await musicState()).can_manage !== control) throw new Error('Wrong music permission');
                if (fixture.unit !== 'alta') {
                    const url = 'https://raw.githubusercontent.com/openai/whisper/main/tests/jfk.flac';
                    if (!(await post(musicPath + '/queue', { url })).ok()) throw new Error('Queue rejected');
                    const item = (await musicState()).queue.at(-1);
                    if (item.name !== fixture.name || item.source !== 'audio') throw new Error('Wrong queued item');
                    for (const action of ['play', 'skip', 'delete']) {
                        if (control && action === 'delete') continue;
                        const response = await post(musicPath + '/' + item.id + '/' + action, {});
                        if (response.status() !== (control ? 200 : 403)) throw new Error(action + ' HTTP ' + response.status());
                    }
                    const exists = (await musicState()).queue.some(row => row.id === item.id);
                    if (exists === control) throw new Error('Unexpected queue mutation');
                }
                for (const message of ['', 'a'.repeat(4001)]) {
                    const invalid = await post('/actions/roxy_chat_action.php', {message, client_request_id:'a'.repeat(32)});
                    if (invalid.status() !== 422) throw new Error('Invalid Roxy message HTTP ' + invalid.status());
                }
                const hrefs = await page.locator('[data-slot="sidebar"] a[href]').evaluateAll(links =>
                    links.map(link => new URL(link.href).pathname));
                const actual = new Set(hrefs.filter(href => universe.includes(href)));
                const expected = new Set(fixture.expected);
                const missing = [...expected].filter(href => !actual.has(href));
                const extra = [...actual].filter(href => !expected.has(href));
                const unavailable = [];
                for (const href of expected) {
                    if (process.env.QA_ALL_ROUTES !== '1' && !representative.has(href)) continue;
                    const response = await context.request.get(base + href, { maxRedirects: 0, timeout: href === '/dashboard/attendance-report' ? 50000 : 30000 });
                    routeChecks++;
                    if (response.status() !== 200) unavailable.push({ href, status: response.status(), location: response.headers().location || null });
                    await response.dispose();
                }
                for (const href of fixture.blocked ?? []) {
                    const response = await context.request.get(base + href, { maxRedirects: 0, timeout: href === '/dashboard/attendance-report' ? 50000 : 30000 });
                    const location = response.headers().location;
                    deniedChecks++;
                    if (response.status() !== 403 && !([302, 303].includes(response.status()) && location === '/dashboard'))
                        unavailable.push({ href, expected: 'denied', status: response.status(), location });
                    await response.dispose();
                }
                if (missing.length || extra.length || errors.length || unavailable.length)
                    failures.push({ name: fixture.name, missing, extra, errors, unavailable });
            } catch (error) {
                failures.push({ name: fixture.name, error: error.message.slice(0, 200) });
            } finally { await context.close(); }
        }
    } finally { await browser.close(); }
    console.log(JSON.stringify({ cases: cases.length, routeChecks, deniedChecks, failures }, null, 2));
    if (failures.length) process.exitCode = 1;
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
