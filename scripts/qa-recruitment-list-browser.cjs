// Read and interact with synthetic candidate records on the isolated QA server.
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM_PATH || undefined,
        headless: true,
        args: ['--no-sandbox'],
    });
    try {
        const page = await browser.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');

        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(base + '/dashboard/candidates?range=all');
            await page.getByRole('heading', { name: 'Recruitment Candidates' }).waitFor();
            const medical = page.getByRole('row').filter({ hasText: 'QA Medical Candidate' });
            await medical.getByText('Preview — belum dikunci').waitFor();
            assert.match(await medical.innerText(), /78/);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
            await medical.getByRole('link', { name: 'QA Medical Candidate' }).click();
            await page.waitForURL('**/dashboard/candidate-details/*');

            await page.goto(base + '/dashboard/assistant-manager-candidates');
            await page.getByRole('heading', { name: 'Assistant Manager Candidates' }).waitFor();
            const batch = page.getByLabel('Periode Pendaftaran');
            assert.match(await batch.innerText(), /Pendaftaran 6 \(Aktif\)/);
            await batch.click();
            await page.getByRole('option', {name:'Semua Pendaftaran'}).click();
            await page.getByRole('button', { name: 'Cari', exact: true }).click();
            const assistant = page.getByRole('row').filter({ hasText: 'QA Assistant Latest' });
            await assistant.getByText('Pendaftaran 4').waitFor();
            assert.match(await assistant.innerText(), /78/);
            assert.equal(await page.getByText('QA Assistant Old', { exact: true }).count(), 0);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        await require('./qa-candidate-decision-browser.cjs').checkDecision(page);
        await require('./qa-identity-ocr-browser.cjs').checkIdentityOcr(page);
        assert.deepEqual(errors, []);
        console.log('Candidate list browser checks passed at 375, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
