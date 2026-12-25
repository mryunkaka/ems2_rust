// Run against an isolated QA server containing the synthetic historical record.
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
        if (!base) throw new Error('QA_BASE_URL is required');
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => !url.pathname.includes('/login'));
        await page.goto(base + '/dashboard');
        await page.getByRole('heading', { name: 'Pharmacy Bonus Leaders' }).waitFor();
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.getByText('Highest Bonus in Range', { exact: true }).waitFor();
            if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) {
                throw new Error('Dashboard bonus leaders overflow at ' + width);
            }
        }
        const recordId = process.env.QA_RECORD_ID || '1';
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(base + '/dashboard/medical-records/' + recordId + '/edit');
            try {
                await page.getByText('Asisten riwayat sumber', { exact: true }).waitFor({ timeout: 10000 });
            } catch (error) {
                console.error('QA page:', page.url(), (await page.locator('body').innerText()).slice(0, 1600), errors);
                throw error;
            }
            await page.getByText('Source Assistant QA', { exact: true }).waitFor();
            if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) {
                throw new Error('Horizontal overflow at ' + width);
            }
        }
        await page.setViewportSize({ width: 375, height: 900 });
        await page.route('**/dashboard/shared-music', route => route.fulfill({
            json: {
                queue: [{ id: 1, name: 'QA', title: 'QA music', source: 'spotify',
                    url: 'https://open.spotify.com/track/123', youtube_id: null }],
                track_id: 1, started_ms: Date.now(), now_ms: Date.now(), can_manage: false,
            },
        }));
        await page.route('https://open.spotify.com/**', route => route.abort());
        await page.getByRole('button', { name: 'Live Music' }).click();
        await page.getByRole('button', { name: 'Aktifkan audio lokal' }).click();
        await page.keyboard.press('Escape');
        const player = page.locator('#shared-music-player-slot');
        await player.getByText('QA music').waitFor();
        await page.getByRole('dialog').waitFor({ state: 'hidden' });
        const form = page.getByPlaceholder('Nama lengkap pasien');
        await form.scrollIntoViewIfNeeded();
        const reachable = await form.evaluate(element => {
            const rect = element.getBoundingClientRect();
            const target = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
            return { reachable: element.contains(target), target: target?.outerHTML.slice(0, 250), rect: rect.toJSON() };
        });
        if (!reachable.reachable) throw new Error('Music player obstructs the form: ' + JSON.stringify(reachable));
        await player.getByRole('button', { name: 'Nonaktifkan audio lokal' }).click();
        await player.getByText('QA music').waitFor({ state: 'hidden' });
        await page.getByPlaceholder('Nama lengkap pasien').fill('Historical Browser Updated');
        const save = page.getByRole('button', { name: 'Simpan Perubahan' });
        await save.click({ timeout: 5000 });
        await page.waitForURL(url => !url.pathname.endsWith('/edit'));
        await require('./qa-specialist-history-browser.cjs')(page, base);
        const leavePage = await browser.newPage({ viewport: { width: 375, height: 900 } });
        await require('./qa-leave-tables-browser.cjs')(leavePage, base);
        await leavePage.close();
        if (errors.length) throw new Error(errors.join('; '));
        console.log('Historical edit and specialist history: browser checks passed.');
    } finally {
        await browser.close();
    }
}

main().catch(error => { console.error(error.message); process.exitCode = 1; });
