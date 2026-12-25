const assert = require('node:assert/strict');

const image = {
    name: 'qa-identity.png',
    mimeType: 'image/png',
    buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAIAAAD8GO2jAAAAKUlEQVR4nO3NMQEAAAjDMMC/52ECvlRA00nqs3m9AwAAAAAAAAAAgMMWx/EDPS4YA2MAAAAASUVORK5CYII=', 'base64'),
};

async function checkIdentityOcr(page) {
    const base = process.env.QA_BASE_URL;
    const cookies = await page.context().cookies(base);
    const token = cookies.find(cookie => cookie.name === 'XSRF-TOKEN');
    assert.ok(token, 'Authenticated session must have a CSRF cookie');
    const endpoint = base + '/dashboard/pharmacy-summary/identity-ocr';
    const missing = await page.context().request.post(endpoint, { data: {}, headers: { Accept: 'application/json' } });
    assert.equal(missing.status(), 419);
    const protectedRequest = await page.context().request.post(endpoint, {
        data: {}, headers: { Accept: 'application/json', 'X-XSRF-TOKEN': decodeURIComponent(token.value) },
    });
    assert.equal(protectedRequest.status(), 422);
    const preflight = '**/dashboard/identity_test.php';
    await page.route(preflight, route => route.fulfill({ json: { ok: true, cached: false } }));
    await page.goto(base + '/dashboard/identity-scanner');
    const responsePromise = page.waitForResponse(response =>
        response.url().endsWith('/dashboard/pharmacy-summary/identity-ocr') && response.request().method() === 'POST');
    await page.getByText('Layanan OCR siap digunakan.').waitFor();
    await page.getByLabel('Foto identitas', { exact: true }).setInputFiles(image);
    const response = await responsePromise;
    const headers = await response.request().allHeaders();
    assert.ok(headers['x-xsrf-token'], 'OCR request must include the session CSRF token');
    assert.notEqual(response.status(), 419);
    await page.getByRole('alert').waitFor();
    await page.unroute(preflight);

    await page.goto(base + '/dashboard/pharmacy-summary');
    await page.getByRole('button', { name: 'Scan KTP' }).click();
    const dialog = page.getByRole('dialog', { name: 'Scan Identitas' });
    await dialog.locator('input[type=file]').setInputFiles(image);
    const pharmacyResponse = page.waitForResponse(result =>
        new URL(result.url()).pathname === '/dashboard/pharmacy-summary/identity-ocr' && result.request().method() === 'POST');
    await dialog.getByRole('button', { name: 'Periksa dan isi Citizen ID' }).click();
    const result = await pharmacyResponse;
    assert.ok((await result.request().allHeaders())['x-xsrf-token']);
    assert.notEqual(result.status(), 419);
    console.log('Identity scanner and pharmacy OCR requests include CSRF headers.');
}

module.exports = { checkIdentityOcr };
