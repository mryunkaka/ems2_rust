const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

test('HTTP audit checks requests through the pharmacy JSON wrapper alias', () => {
    const source = fs.mkdtempSync(path.join(os.tmpdir(), 'ems2-http-audit-'));
    try {
        for (const directory of ['dashboard', 'partials', 'assets', 'auth', 'public']) {
            fs.mkdirSync(path.join(source, directory));
        }
        const fixture = path.join(source, 'dashboard', 'fixture.php');
        function audit(method) {
            fs.writeFileSync(fixture, `<script>
                const fetchJson = window.EMSRealtime && typeof window.EMSRealtime.safeFetchJSON === 'function'
                    ? window.EMSRealtime.safeFetchJSON : null;
                fetchJson(window.emsUrl('/actions/save_farmasi_settings.php'), { method: '${method}' });
            </script>`);
            const result = spawnSync(process.execPath, [path.join(__dirname, 'audit-ems2-http-methods.cjs'), source],
                { encoding: 'utf8' });
            assert.ok(result.stdout, result.stderr);
            return { code: result.status, report: JSON.parse(result.stdout) };
        }
        const valid = audit('POST');
        assert.equal(valid.code, 0);
        assert.equal(valid.report.checkedWrapperFetch, 1);
        const invalid = audit('GET');
        assert.equal(invalid.code, 1);
        assert.equal(invalid.report.mismatches[0].url, '/actions/save_farmasi_settings.php');
        assert.equal(invalid.report.mismatches[0].method, 'GET');
        assert.deepEqual(invalid.report.mismatches[0].registered, ['POST']);

        const publicForm = path.join(source, 'public', 'index.php');
        fs.writeFileSync(publicForm, '<form method="post"></form>');
        assert.equal(audit('POST').code, 0);
        fs.writeFileSync(publicForm, '<form action="recruitment_submit.php" method="get"></form>');
        const invalidPublic = audit('POST');
        assert.equal(invalidPublic.code, 1);
        assert.equal(invalidPublic.report.mismatches[0].url, '/public/recruitment_submit.php');
    } finally {
        fs.rmSync(source, { recursive: true, force: true });
    }
});

test('HTTP audit distinguishes forwarded requests and browser storage from unknown URLs', () => {
    const source = fs.mkdtempSync(path.join(os.tmpdir(), 'ems2-http-dynamic-'));
    try {
        for (const directory of ['dashboard', 'partials', 'assets', 'auth', 'public']) {
            fs.mkdirSync(path.join(source, directory));
        }
        const fixture = path.join(source, 'dashboard', 'fixture.php');
        const script = `<script>
            function safeFetchJSON(url) { return fetch(url); }
            function createPollingTask(config) {
                async function run() { return safeFetchJSON(config.url); }
            }
            function loadFromLocalStorage() { return JSON.parse(localStorage.getItem('image')); }
            function saveToLocalStorage(image) { reader.readAsDataURL(image); }
            function preview() {
                const stored = loadFromLocalStorage();
                return fetch(stored.image);
            }
        </script>`;
        const audit = () => {
            const result = spawnSync(process.execPath, [path.join(__dirname, 'audit-ems2-http-methods.cjs'), source],
                { encoding: 'utf8' });
            return { code: result.status, report: JSON.parse(result.stdout) };
        };
        fs.writeFileSync(fixture, script);
        const valid = audit();
        assert.equal(valid.code, 0);
        assert.deepEqual(valid.report.classifiedCalls.map(x => x.kind),
            ['forwarded_request', 'polling_forward', 'browser_storage_image']);
        fs.writeFileSync(fixture, script + '<script>fetch(unknownUrl);</script>');
        const invalid = audit();
        assert.equal(invalid.code, 1);
        assert.equal(invalid.report.unresolvedCalls[0].expression, 'unknownUrl');
        fs.writeFileSync(fixture, script + '<script>safeFetchJSON(unknownUrl);</script>');
        const invalidWrapper = audit();
        assert.equal(invalidWrapper.code, 1);
        assert.equal(invalidWrapper.report.unresolvedCalls[0].expression, 'wrapper:Identifier');
    } finally {
        fs.rmSync(source, { recursive: true, force: true });
    }
});
