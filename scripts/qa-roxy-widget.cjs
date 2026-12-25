const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);

async function main() {
    const base = process.env.QA_BASE_URL;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill('QA Chat Staff');
        await page.locator('#auth-login-pin').fill('1234');
        await page.getByRole('button', { name: /sign in|masuk/i }).click();
        await page.waitForURL('**/dashboard**');
        await page.getByRole('button', { name: 'Roxy', exact: true }).click();
        const message = 'Halo Roxy dari akun uji';
        await page.getByLabel('Pesan untuk Roxy').fill(message);
        const sent = page.waitForResponse(r => r.url() === base + '/actions/roxy_chat_action.php' && r.request().method() === 'POST');
        await page.getByRole('button', { name: 'Kirim', exact: true }).click();
        const response = await sent;
        assert.equal(response.status(), 200);
        const result = await response.json();
        assert.equal(result.success, true);
        const url = base + '/ajax/roxy_conversations.php?action=messages&conversation_id=' + result.conversation_id;
        const history = await (await page.request.get(url)).json();
        assert.equal(history.messages.filter(row => row.content === message).length, 1);
        assert.equal(history.pending_jobs.length, 1);
        assert.equal(history.pending_jobs[0].status, 'queued');
        assert.deepEqual(errors, []);
        console.log('Roxy widget sent one message and queued one reply.');
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
