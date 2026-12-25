module.exports = async function verifySpecialistHistory(page, base) {
    await page.setViewportSize({ width: 375, height: 900 });
    await page.goto(base + '/dashboard/specialist-medics');
    await page.getByRole('heading', { name: 'Specialist Medical Staff' }).waitFor();
    const statusColumn = await page.getByRole('columnheader', {name: 'Status', exact:true}).evaluate(cell => cell.cellIndex);
    for (const label of ['Paramedic', 'Co. Asst', 'Dokter Umum', 'Dokter Spesialis', 'Semua']) {
        await page.getByRole('button', { name: label, exact: true }).click();
        const rows = await page.getByRole('table').locator('tbody tr').evaluateAll(elements =>
            elements.map(element => Array.from(element.querySelectorAll('td'), cell => cell.textContent?.trim())));
        const cardValue = async name => Number(await page.getByText(name, { exact: true }).first()
            .locator('..').locator('p').last().innerText());
        if (await cardValue('Total Medis') !== rows.length ||
            await cardValue('Available') !== rows.filter(row => row[statusColumn] === 'Available').length ||
            await cardValue('Cuti') !== rows.filter(row => ['On Leave', 'Scheduled Leave', 'Cuti'].includes(row[statusColumn])).length) {
            throw new Error('Specialist summary does not match position filter');
        }
    }
    await page.goto(base + '/dashboard/specialist-assessments');
    const table = page.getByRole('table');
    await table.getByRole('columnheader', { name: /Assessor/ }).waitFor();
    if (await table.locator('tbody tr').count() !== 10) throw new Error('Assessment pagination failed');
    await page.getByRole('button', { name: 'Berikutnya' }).click();
    if (await table.locator('tbody tr').count() !== 2) throw new Error('Second page failed');
    await page.getByLabel('Cari riwayat').fill('QA Specialist 1');
    if (await table.locator('tbody tr').count() !== 4) throw new Error('History search failed');
    await table.getByRole('button', { name: /Kode/ }).click();
    if (await table.getByRole('columnheader', { name: /Kode/ }).getAttribute('aria-sort') !== 'ascending') {
        throw new Error('History sorting failed');
    }
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) {
        throw new Error('Assessment page overflows mobile viewport');
    }
    await page.goto(base + '/dashboard/specialist-authorizations');
    await table.getByRole('cell', { name: 'Bedah' }).waitFor();
    await table.getByRole('columnheader', { name: /Periode/ }).waitFor();
    await table.getByRole('cell', { name: 'Lingkup QA' }).waitFor();
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) {
        throw new Error('Authorization page overflows mobile viewport');
    }
};
