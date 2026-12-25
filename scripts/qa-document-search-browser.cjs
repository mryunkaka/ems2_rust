// Check document search highlighting and first-match navigation against an isolated database.
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage({ viewport: { width: 1024, height: 720 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        const base = process.env.QA_BASE_URL;
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('Programmer Roxwood');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.goto(base + '/dashboard/documents');
        await page.getByRole('link', { name: 'Search navigation QA' }).first().waitFor();
        await page.getByLabel('Cari isi dokumen').fill('Unique search phrase');
        const result = page.locator('a[href*="?q=Unique%20search%20phrase"]').first();
        await result.waitFor();
        await result.click();
        await page.locator('mark').first().waitFor();
        await page.waitForURL('**/dashboard/documents/*?q=*');
        await page.goto(base + '/dashboard/document_view.php?id=' + process.env.QA_DOCUMENT_ID + '&q=Unique%20search%20phrase');
        const hit = page.locator('mark').first();
        await hit.waitFor();
        await page.getByText('QA Uploader', { exact: true }).waitFor();
        await page.getByText('Tag: QA tag').waitFor();
        await page.getByText('21 Dec 2026 09:30', { exact: true }).waitFor();
        await page.getByText('TXT · 2 KB', { exact: true }).waitFor();
        if ((await hit.textContent()) !== 'Unique search phrase') throw new Error('Incorrect first match');
        await page.waitForFunction(() => {
            const mark = document.querySelector('mark');
            if (!mark) return false;
            const rect = mark.getBoundingClientRect();
            return rect.top >= 0 && rect.bottom < innerHeight;
        });
        await page.goto(base + '/dashboard/documents/' + process.env.QA_DOCUMENT_ID);
        await page.getByRole('heading', { name: 'Search navigation QA' }).waitFor();
        if (await page.locator('mark').count()) throw new Error('Unexpected highlight without query');
        if (errors.length) throw new Error(errors.join('; '));
        console.log('Legacy search navigation, first match and plain detail OK');
    } finally {
        await browser.close();
    }
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
