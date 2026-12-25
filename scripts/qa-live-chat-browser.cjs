const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM_PATH,
        headless: true,
        args: ['--no-sandbox'],
    });
    const errors = [];
    try {
        const base = process.env.QA_BASE_URL;
        async function applicant(name, citizen) {
            const context = await browser.newContext({ viewport: { width: 375, height: 850 } });
            const page = await context.newPage();
            page.on('pageerror', error => errors.push(error.message));
            await page.goto(base + '/public/recruitment/medical');
            await page.locator('#name').fill(name);
            await page.locator('#citizen').fill(citizen);
            await page.getByRole('button', { name: 'Lanjutkan' }).click();
            await page.waitForURL('**/public/recruitment/medical/form');
            await page.getByRole('button', { name: 'Live Chat' }).click();
            await page.getByPlaceholder('Tulis pesan...').waitFor();
            return page;
        }
        const first = await applicant('QA First', 'QAFIRST');
        await first.getByPlaceholder('Tulis pesan...').fill('Question from first applicant');
        await first.getByRole('button', { name: 'Kirim' }).click();
        await first.getByText('Question from first applicant', { exact: true }).waitFor();
        const second = await applicant('QA Second', 'QASECOND');
        assert.equal(await second.getByText('Question from first applicant', { exact: true }).count(), 0);

        const staff = await browser.newPage({ viewport: { width: 1440, height: 900 } });
        staff.on('pageerror', error => errors.push(error.message));
        await staff.goto(base + '/login');
        await staff.locator('#auth-login-name').fill('QA Chat Staff');
        await staff.locator('#auth-login-pin').fill('1234');
        await staff.getByRole('button', { name: /sign in|masuk/i }).click();
        await staff.waitForURL(url => url.pathname !== '/login');
        await staff.getByRole('button', { name: 'Live Chat' }).click();
        const message = staff.locator('article').filter({ hasText: 'Question from first applicant' });
        try {
            await message.getByRole('button', { name: 'Balas' }).click({ timeout: 10000 });
        } catch (error) {
            console.error('Staff page:', staff.url(), (await staff.locator('body').innerText()).slice(-2500));
            throw error;
        }
        await staff.getByPlaceholder('Tulis pesan...').fill('Answer for first applicant');
        await staff.getByRole('button', { name: 'Kirim' }).click();
        await first.getByText('Answer for first applicant', { exact: true }).waitFor({ timeout: 15000 });
        const secondRefresh = await second.waitForResponse(response =>
            response.url().endsWith('/public/recruitment/medical/live-chat') && response.request().method() === 'GET');
        const secondMessages = (await secondRefresh.json()).messages;
        assert.equal(secondMessages.some(message => message.message.includes('first applicant')), false);
        assert.equal(await second.getByText('Answer for first applicant', { exact: true }).count(), 0);
        assert.deepEqual(errors, []);
        console.log('Live Chat browser QA passed for staff and two isolated applicants.');
    } finally {
        await browser.close();
    }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
