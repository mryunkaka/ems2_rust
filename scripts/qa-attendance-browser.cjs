const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        const base = process.env.QA_BASE_URL;
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(base + '/login');
        await page.getByLabel('Nama Lengkap').fill('QA Attendance Director');
        await page.getByLabel('PIN', { exact: true }).fill('1234');
        await page.getByRole('button', { name: 'Sign in', exact: true }).click();
        await page.waitForURL('**/dashboard**');
        for (const width of [390, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(base + '/dashboard/web-work-hours?range=custom&start=2026-12-01&end=2026-12-01');
            await page.getByRole('table').getByText('QA Attendance Director', { exact: true }).waitFor();
            assert.equal(await page.getByRole('cell', { name: '00:02:03', exact: true }).count(), 1);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
            await page.goto(base + '/dashboard/attendance-report');
            await page.getByRole('combobox', { name: 'Jenis Laporan' }).click();
            await page.getByRole('option', { name: 'Custom', exact: true }).click();
            await page.getByLabel('Dari tanggal').fill('2026-12-01');
            await page.getByLabel('Sampai', { exact: true }).fill('2026-12-07');
            const href = await page.getByRole('link', { name: 'Download Excel' }).getAttribute('href');
            const query = new URL(href, base).searchParams;
            assert.equal(query.get('range'), 'custom');
            assert.equal(query.get('start'), '2026-12-01');
            assert.equal(query.get('end'), '2026-12-07');
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        assert.deepEqual(errors, []);
        console.log('Attendance browser QA passed at 390, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
