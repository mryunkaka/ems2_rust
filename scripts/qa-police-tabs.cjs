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
    execFileSync('docker', ['exec', process.env.QA_FIXTURE_CONTAINER, 'psql', '-U', 'qa', '-d', 'qa', '-c',
        "UPDATE user_rh SET division='General Affair' WHERE full_name='QA Music Director'"]);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const context = await browser.newContext();
        const alta = await context.newPage();
        await alta.goto(base + '/login');
        await alta.locator('#auth-login-name').fill(process.env.QA_NAME);
        await alta.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await alta.getByRole('button', { name: /sign in|masuk/i }).click();
        await alta.waitForURL('**/dashboard**');
        await alta.route('**/heli-certificates/duty?*', route => route.fulfill({ json: [] }));
        for (const [route, unit, label] of [
            ['pharmacy-packages', 'alta', 'Alta Hospital'],
            ['medical-records', 'alta', 'Alta Hospital'],
            ['heli-certificates', 'alta', 'Alta Hospital'],
            ['heli-certificates', 'all', 'Semua unit'],
        ]) {
            const response = await alta.goto(base + '/dashboard/' + route + '?unit=' + unit);
            assert.equal(response.status(), 200);
            await alta.locator('main').getByText(label, { exact: true }).filter({ visible: true }).first().waitFor({ timeout: 6000 });
            console.log('Police fixture label', route, unit);
        }
        const path = base + '/dashboard/police-partnership';
        const own = await context.newPage();
        const sql = statement => execFileSync('docker', ['exec', process.env.QA_FIXTURE_CONTAINER,
            'psql', '-U', 'qa', '-d', 'qa', '-Atq', '-c', statement], { encoding: 'utf8' }).trim();
        sql("INSERT INTO police_partnership_records (police_badge_no,action_type,service_date,input_by_name,unit_code) " +
            "VALUES ('QA-TAB','Treatment',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,'QA Tab','alta')");
        await alta.goto(path + '?unit=alta');
        await alta.locator('main header').getByText('Alta Hospital').waitFor({ timeout: 6000 });
        await own.goto(path + '?unit=roxwood');
        await own.locator('main header').getByText('Roxwood Hospital').waitFor({ timeout: 6000 });
        assert.equal(await alta.locator('main header a[href*="police-partnership/recap"]').getAttribute('href'), '/dashboard/police-partnership/recap?unit=alta');
        for (const width of [375, 768, 1440]) {
            await alta.setViewportSize({ width, height: 900 });
            assert.ok(await alta.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 2));
        }
        alta.once('dialog', dialog => dialog.accept());
        await alta.locator('main li').getByRole('button', { name: 'Hapus', exact: true }).click();
        await alta.locator('main [role=status]').getByText('Data input Police berhasil dihapus.').or(alta.locator('main [role=status]').filter({ hasText: 'Data input Police berhasil dihapus.' })).first().waitFor({ timeout: 6000 });
        assert.equal(sql("SELECT count(*) FROM police_partnership_records WHERE police_badge_no='QA-TAB'"), '0');
        assert.equal(new URL(alta.url()).searchParams.get('unit'), 'alta');
        await own.reload();
        await alta.route('**/dashboard/police-partnership?unit=*', route => route.abort());
        const submitted = alta.waitForRequest(r => r.method() === 'POST' && r.url().startsWith(path));
        await alta.getByRole('button', { name: 'Simpan Input' }).click();
        assert.equal(new URL((await submitted).url()).searchParams.get('unit'), 'alta');
        console.log('Police two tabs OK');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error.name, error.message.split('\n')[0].slice(0,100), error.stack?.split('\n').find(s => s.includes('qa-police-tabs.cjs'))); process.exitCode = 1; });
