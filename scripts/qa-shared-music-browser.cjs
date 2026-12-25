const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH || 'playwright-core');

async function main() {
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, headless: true, args: ['--no-sandbox'] });
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    try {
        await page.route('https://www.youtube.com/iframe_api', route => route.fulfill({
            contentType: 'application/javascript', body: `
                window.YT = { Player: class {
                    constructor(element, options) {
                        this.events = options.events; this.time = 0; this.calls = 0;
                        setTimeout(() => this.events.onReady({ target: this }), 0);
                    }
                    seekTo(t) { this.time = t; }
                    getCurrentTime() { return this.time; }
                    getDuration() { return 120; }
                    playVideo() {
                        if (++this.calls === 1) this.events.onAutoplayBlocked();
                        else this.events.onStateChange({ data: 1, target: this });
                    }
                    destroy() {}
                }};
                window.onYouTubeIframeAPIReady();`,
        }));
        await page.goto(process.env.QA_BASE_URL + '/login');
        await page.locator('#auth-login-name').fill('QA Music Director');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL(url => url.pathname !== '/login');
        await page.getByRole('button', { name: 'Live Music' }).click();
        await page.getByPlaceholder('https://...').fill('https://www.youtube.com/watch?v=abcdefghijk');
        await page.getByRole('button', { name: 'Tambah ke antrean' }).click();
        await page.getByRole('button', { name: 'Aktifkan audio lokal' }).click();
        await page.keyboard.press('Escape');
        await page.getByRole('button', { name: 'Aktifkan audio YouTube' }).waitFor({ timeout: 20000 });
        await page.getByRole('button', { name: 'Aktifkan audio YouTube' }).click();
        await page.getByRole('button', { name: 'Aktifkan audio YouTube' }).waitFor({ state: 'hidden' });
        const before = await (await page.request.get(process.env.QA_BASE_URL + '/dashboard/shared-music')).json();
        await page.getByRole('button', { name: 'Jeda lokal' }).click();
        await page.getByRole('button', { name: 'Putar lokal' }).waitFor();
        const after = await (await page.request.get(process.env.QA_BASE_URL + '/dashboard/shared-music')).json();
        assert.equal(after.track_id, before.track_id);
        assert.equal(after.started_ms, before.started_ms);
        await page.reload();
        await page.getByRole('button', { name: 'Putar lokal' }).waitFor();
        await page.getByRole('button', { name: 'Putar lokal' }).click();
        await page.getByRole('button', { name: 'Jeda lokal' }).waitFor();
        console.log('Shared music local pause, persistence, resume and blocked autoplay passed.');
    } catch (error) {
        console.error('Page', page.url(), 'errors', errors, 'body', (await page.locator('body').innerText()).slice(-2500));
        throw error;
    } finally { await browser.close(); }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
