const test = require('node:test');
const assert = require('node:assert/strict');
const { failedCheck } = require('./qa-live-migration-pages.cjs');

test('restricted pages must return 403 even when a successful page renders', () => {
    const page = { expectDenied: true, status: 403, rendered: false, errors: [] };
    assert.equal(failedCheck(page), false);
    for (const status of [200, 401, 404, 500, undefined])
        assert.equal(failedCheck({ ...page, status, rendered: true }), true);
    assert.equal(failedCheck({ ...page, errors: ['HTTP 500'] }), true);
    assert.equal(failedCheck({ ...page, expectDenied: false }), true);
    assert.equal(failedCheck({ status: 200, rendered: true, errors: [] }), false);
});
