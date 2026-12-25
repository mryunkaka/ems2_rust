const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

function audit(content) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ems-http-audit-'));
    try {
        for (const directory of ['dashboard', 'partials', 'assets', 'auth']) fs.mkdirSync(path.join(root, directory));
        fs.writeFileSync(path.join(root, 'dashboard', 'example.php'), content);
        const result = spawnSync(process.execPath, [path.resolve(__dirname, '../audit-ems2-http-methods.cjs'), root],
            { encoding: 'utf8' });
        return { status: result.status, report: JSON.parse(result.stdout) };
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
}

test('checks URL bindings, PHP URLs and request wrappers', () => {
    const result = audit(`<script>
      const endpoint = <?= json_encode(ems_url('/ajax/ai_queue_work.php')) ?>;
      safeFetchJSON(endpoint, { method: 'POST' });
      const status = new URL('/ajax/ai_queue_status.php', window.location.origin);
      fetch(status.toString());
    </script>`);
    assert.equal(result.status, 0);
    assert.equal(result.report.checkedWrapperFetch, 1);
    assert.equal(result.report.checkedFetch, 1);
});

test('reports incorrect methods behind bindings', () => {
    const result = audit(`<script>
      const endpoint = '/ajax/ai_queue_work.php';
      fetch(endpoint);
    </script>`);
    assert.equal(result.status, 1);
    assert.equal(result.report.mismatches[0].url, '/ajax/ai_queue_work.php');
});
