const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

async function click(url, tabs) {
    const origin = 'https://example.test';
    const events = {};
    const actions = [];
    const self = {
        location: { origin },
        addEventListener: (name, handler) => { events[name] = handler; },
        clients: {
            matchAll: async () => tabs.map(tab => ({
                url: origin + tab,
                navigate: async () => actions.push('navigate'),
                focus: async () => actions.push('focus ' + tab),
            })),
            openWindow: async target => actions.push('open ' + target),
        },
    };
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../public/push-worker.js'), 'utf8'), { self, URL });
    let pending;
    events.notificationclick({ notification: { close() {}, data: { url } }, waitUntil(promise) { pending = promise; } });
    await pending;
    return actions;
}

test('notification never replaces another tab or a filtered workspace', async () => {
    const tabs = ['/dashboard/medical-records/create', '/dashboard/pharmacy-summary?unit=alta'];
    assert.deepEqual(await click('/dashboard/pharmacy-summary', tabs), ['open https://example.test/dashboard/pharmacy-summary']);
    assert.deepEqual(await click('/dashboard', [...tabs, '/dashboard']), ['focus /dashboard']);
});

test('only local approved destinations can open', async () => {
    for (const url of ['https://external.invalid/', '//external.invalid', undefined])
        assert.deepEqual(await click(url, []), ['open https://example.test/dashboard']);
});
