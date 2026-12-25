// Exercise decision views using only the isolated browser QA database.
const assert = require('node:assert/strict');

async function checkDecision(page) {
    const errors = [];
    const onError = error => errors.push(error.message);
    page.on('pageerror', onError);
    const base = process.env.QA_BASE_URL;
    try {
        for (const width of [375, 768, 1440]) {
            await page.setViewportSize({ width, height: 900 });
            await page.goto(base + '/dashboard/candidate-decisions/' + process.env.QA_PREVIEW_ID);
            await page.getByRole('heading', { name: 'Pratinjau Keputusan' }).waitFor();
            assert.equal(await page.getByRole('button', { name: 'Simpan Keputusan' }).count(), 0);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);

            await page.goto(base + '/dashboard/candidate-decisions/' + process.env.QA_DECISION_ID);
            await page.getByRole('heading', { name: 'Final Decision' }).waitFor();
            await page.getByRole('button', { name: 'Simpan Keputusan' }).waitFor();
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 2), false);
        }

        const override = page.getByRole('checkbox', { name: /Tidak diloloskan karena alasan tertentu|Loloskan dengan catatan/ });
        assert.equal(await page.locator('#reason').count(), 0);
        await override.check();
        await page.locator('#reason').fill('Hasil penilaian QA sintetis.');
        if (await page.locator('#pin').count()) await page.locator('#pin').fill('1234');
        await override.uncheck();
        assert.equal(await page.locator('#reason').count(), 0);
        await override.check();
        await page.locator('#reason').fill('Hasil penilaian QA sintetis.');
        if (await page.locator('#pin').count()) await page.locator('#pin').fill('1234');
        page.once('dialog', dialog => dialog.accept());
        await page.getByRole('button', { name: 'Simpan Keputusan' }).click();
        await page.getByRole('heading', { name: 'Keputusan Telah Ditentukan' }).waitFor();
        assert.equal(await page.getByRole('button', { name: 'Simpan Keputusan' }).count(), 0);
        assert.deepEqual(errors, []);
        console.log('Candidate decision browser checks and isolated override passed at 375, 768 and 1440 px.');
    } finally {
        page.off('pageerror', onError);
    }
}

module.exports = { checkDecision };
