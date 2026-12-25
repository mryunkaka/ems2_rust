const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA History Manager');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(base + '/dashboard/candidate-details/' + process.env.QA_CANDIDATE_ID);
            await page.getByRole('heading', { name: 'Riwayat Interview EMS2' }).waitFor();
            const questions = page.locator('details').filter({ hasText: 'Pertanyaan sumber (1)' });
            const scores = page.locator('details').filter({ hasText: 'Penilaian sumber (1)' });
            assert.equal(await questions.locator('p').first().isVisible(), false);
            await questions.locator(':scope > summary').click();
            await questions.getByText('Pertanyaan sintetis').waitFor();
            await questions.getByText('Nilai 4').waitFor();
            await questions.getByText('Kategori QA · QA').waitFor();
            await questions.getByText('Panduan jawaban').click();
            await questions.getByText('Panduan baik QA', { exact: false }).waitFor();
            await questions.getByText('Panduan kurang baik QA', { exact: false }).waitFor();
            await scores.locator('summary').click();
            await scores.getByText('Catatan sintetis').waitFor();
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }
        assert.deepEqual(errors, []);
        console.log('Interview history browser checks passed at 375, 768 and 1440 px.');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
