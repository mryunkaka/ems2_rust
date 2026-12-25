const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_CORE_PATH);
const { execFileSync } = require('node:child_process');

async function main() {
    const { QA_BASE_URL: base, QA_FIXTURE_CONTAINER: db, QA_SCREEN_DIR: dir } = process.env;
    assert.match(base, /^http:\/\/127\.0\.0\.1:\d+$/);
    assert.match(db, /^ems2-migration-browser-qa-\d+$/);
    const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] });
    try {
        const page = await browser.newPage();
        page.setDefaultTimeout(20000);
        await page.goto(base + '/login');
        await page.locator('#auth-login-name').fill(process.env.QA_NAME);
        await page.locator('#auth-login-pin').fill(process.env.QA_PIN);
        await page.getByRole('button', {name:/sign in|masuk/i}).click();
        await page.waitForURL('**/dashboard**');
        execFileSync('docker', ['exec', db, 'psql', '-U', 'qa', '-d', 'qa', '-v', 'ON_ERROR_STOP=1', '-c',
            "UPDATE user_rh SET tanggal_lahir_ic=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - interval '24 years' WHERE full_name='Medical Browser QA'"]);
        for (const [width,height] of [[375,812],[768,1024],[1366,768],[1440,900],[1920,1080]]) {
            console.log("Viewport", width, height);
            await page.setViewportSize({width,height});
            await page.emulateMedia({colorScheme: width === 768 || width === 1440 ? 'dark' : 'light'});
            await page.evaluate(() => localStorage.clear());
            await page.goto(base + '/dashboard/pharmacy-summary');
            const modal = page.getByRole('dialog', {name:'Ulang Tahun Hari Ini'});
            await modal.waitFor();
            await page.waitForTimeout(300);
            if (dir) await page.screenshot({path: dir + '/birthday-' + width + '.jpg'});
            const box = await modal.boundingBox();
            assert.ok(Math.abs(box.x*2+box.width-width)<5 && Math.abs(box.y*2+box.height-height)<5 && box.width<=450);
            assert.ok(await page.locator('[data-slot=dialog-overlay]').evaluate(el =>
                getComputedStyle(el).backgroundColor !== 'rgba(0, 0, 0, 0)' && el.contains(document.elementFromPoint(5,5))));
            await page.mouse.wheel(0, 400);
            await page.waitForTimeout(120);
            assert.equal(await page.locator('[data-slot=sidebar-inset]').evaluate(el => el.scrollTop), 0);
            await page.keyboard.press('Tab');
            assert.ok(await modal.evaluate(el => el.contains(document.activeElement)));
            if (width === 768) await page.keyboard.press('Escape');
            else await modal.getByRole('button',{name:'Tutup'}).click();
            await modal.waitFor({state:'hidden'});
            await page.waitForFunction(() => !!document.activeElement?.closest('[data-slot=sidebar-inset]'));
            await page.reload();
            await page.locator('[data-slot=sidebar-inset]').waitFor();
            await page.waitForTimeout(300);
            assert.equal(await modal.count(),0);
            if (width === 375) {
                await page.locator('[data-slot=sidebar-trigger]:visible').first().click();
                await page.getByRole('dialog', {name:'Sidebar'}).waitFor();
            }
            const link = page.locator('a[href="/dashboard/pharmacy-packages"]:visible').first();
            await link.waitFor();
            assert.ok(await link.evaluate(el => el.scrollWidth <= el.clientWidth + 1 &&
                [...el.querySelectorAll('span')].every(span => span.scrollWidth <= span.clientWidth + 1)));
            if (dir) await page.screenshot({path: dir + '/sidebar-' + width + '.jpg', animations:'disabled'});
            if (width === 375) {
                await page.keyboard.press('Escape');
                await page.getByRole('dialog', {name:'Sidebar'}).waitFor({state:'hidden'});
            }
            const picker = page.getByRole('combobox', {name:'Pilihan Paket'});
            await picker.click();
            await page.getByRole('option',{name:'Paket Custom'}).click();
            await page.getByRole('combobox',{name:'Paket Bandage'}).waitFor();
            await picker.click();
            await page.getByRole('option',{name:'Pilih paket combo'}).click();
            await page.getByRole('combobox',{name:'Paket Bandage'}).waitFor({state:'hidden'});
        }
        execFileSync('docker', ['exec', db, 'psql', '-U', 'qa', '-d', 'qa', '-v', 'ON_ERROR_STOP=1', '-c', `
            INSERT INTO announcements(title,message,target_type,target_user_id)
            SELECT 'Pengumuman QA','Pesan QA','user',id FROM user_rh WHERE full_name='Programmer Roxwood';
            UPDATE user_rh SET tanggal_masuk=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - interval '3 years',
                last_farmasi_web_login_at=CURRENT_TIMESTAMP WHERE full_name='Medical Browser QA';
            INSERT INTO work_anniversary_greetings(user_id,anniversary_year,greeting)
            SELECT id,extract(year FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),repeat('Apresiasi QA ',200)
            FROM user_rh WHERE full_name='Medical Browser QA';`]);
        await page.evaluate(() => localStorage.clear());
        await page.reload();
        for (const name of ['Pengumuman QA', 'Ulang Tahun Hari Ini', 'Apresiasi Masa Kerja']) {
            const dialog = page.getByRole('dialog',{ name });
            await dialog.getByRole('button',{name:'Tutup'}).click();
        }
        await page.getByRole('dialog').waitFor({state:'hidden'});
    } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
