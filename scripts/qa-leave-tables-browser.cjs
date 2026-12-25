module.exports = async function verifyLeaveTables(page, base) {
    await page.goto(base + '/login');
    await page.locator('#auth-login-name').fill('QA Leave Manager');
    await page.locator('#auth-login-pin').fill('1234');
    await page.getByRole('button', { name: /sign in|masuk/i }).click();
    await page.waitForURL(url => !url.pathname.includes('/login'));
    await page.goto(base + '/dashboard/leave-monitoring?batch=77');
    const table = page.getByRole('table');
    await table.getByRole('columnheader', { name: /Nama/ }).waitFor();
    if (await table.locator('tbody tr').count() !== 10) throw new Error('Monitoring page size failed');
    await page.getByRole('button', { name: 'Berikutnya' }).click();
    await page.getByText(/Halaman 2 dari 3/).waitFor();
    await table.getByRole('button', { name: /Nama/ }).click();
    if (await table.getByRole('columnheader', { name: /Nama/ }).getAttribute('aria-sort') !== 'ascending') {
        throw new Error('Monitoring sorting failed');
    }
    await page.getByPlaceholder('Cari nama medis').fill('QA Leave 30');
    if (await table.locator('tbody tr').count() !== 1) throw new Error('Monitoring search failed');
    for (const width of [375, 768, 1440]) {
        await page.setViewportSize({ width, height: 900 });
        if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) throw new Error('Monitoring overflow');
    }
    await page.goto(base + '/dashboard/leave-history');
    await table.getByRole('columnheader', { name: /Tanggal Pengajuan/ }).waitFor();
    if (await table.locator('tbody tr').count() !== 25) throw new Error('History page size failed');
    await page.getByRole('button', { name: 'Berikutnya' }).click();
    if (await table.locator('tbody tr').count() !== 5) throw new Error('History second page failed');
    await table.getByRole('button', { name: /Nama Medis/ }).click();
    await table.getByRole('button', { name: /Nama Medis/ }).click();
    if (await table.getByRole('columnheader', { name: /Nama Medis/ }).getAttribute('aria-sort') !== 'descending') {
        throw new Error('History descending sort failed');
    }
    await page.getByPlaceholder('Cari nama, kode, atau status').fill('QA Leave 30');
    if (await table.locator('tbody tr').count() !== 1) throw new Error('History search failed');
    await page.setViewportSize({ width: 375, height: 900 });
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) throw new Error('History overflow');
};
