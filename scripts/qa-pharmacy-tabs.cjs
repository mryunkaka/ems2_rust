const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

function grant(enabled) {
    const name = process.env.QA_FIXTURE_CONTAINER;
    assert.match(name, /^ems2-live-chat-browser-qa-\d+$/);
    const sql = "UPDATE user_rh SET can_view_all_units=" + Number(enabled) +
        " WHERE full_name='QA Music Director' AND unit_code='roxwood'";
    assert.equal(execFileSync('docker', ['exec', name, 'psql', '-U', 'qa', '-d', 'qa', '-c', sql],
        { encoding: 'utf8' }).trim(), 'UPDATE 1');
}

async function main() {
    const base = process.env.QA_BASE_URL;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    grant(true);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext();
        const alta = await context.newPage();
        await alta.goto(base + '/login');
        await alta.locator('#auth-login-name').fill(process.env.QA_NAME);
        await alta.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await alta.getByRole('button', { name: /sign in|masuk/i }).click();
        await alta.waitForURL('**/dashboard**');
        const path = base + '/dashboard/pharmacy-summary';
        const own = await context.newPage();
        for (const [tab, unit] of [[alta, 'alta'], [own, 'roxwood']]) {
            await tab.goto(path + '?unit=' + unit);
            await tab.locator('nav[aria-label="Unit"] a.bg-primary').waitFor();
            assert.ok((await tab.locator('nav[aria-label="Unit"] a.bg-primary').getAttribute('href')).includes('unit=' + unit));
        }
        grant(false);
        for (const unit of ['alta', 'invalid', 'roxwood']) {
            const status = await alta.evaluate(async unit => {
                const csrf = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN=')).split('=').slice(1).join('=');
                const response = await fetch('/dashboard/pharmacy-summary/settings?unit=' + unit, {
                    method: 'POST', redirect: 'manual',
                    headers: { 'X-XSRF-TOKEN': decodeURIComponent(csrf), 'Content-Type': 'application/json', Accept: 'application/json' },
                    body: JSON.stringify({ max_online_medics: 9, max_duty_minutes: 0, auto_offline_minutes: 5, cooldown_minutes: 0 }),
                });
                return response.type === 'opaqueredirect' ? 'redirect' : response.status;
            }, unit);
            console.log('Tabs', unit, status);
            assert.equal(status, unit === 'roxwood' ? 'redirect' : 403);
            const count = execFileSync('docker', ['exec', process.env.QA_FIXTURE_CONTAINER,
                'psql', '-U', 'qa', '-d', 'qa', '-Atq', '-c',
                "SELECT count(*) FROM farmasi_online_settings WHERE max_online_medics=9 AND unit_code='roxwood'"],
                { encoding: 'utf8' }).trim();
            assert.equal(count, unit === 'roxwood' ? '1' : '0');
        }
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error.name, error.stack?.split('\n').find(s => s.includes('qa-pharmacy-tabs.cjs'))); process.exitCode = 1; });
