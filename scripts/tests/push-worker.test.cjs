const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

function worker() {
    const listeners = {};
    const notifications = [];
    const opened = [];
    const self = {
        location: {origin: 'https://example.test'},
        addEventListener: (name, handler) => { listeners[name] = handler; },
        registration: {showNotification: async (title, options) => notifications.push({title, options})},
        clients: {matchAll: async () => [], openWindow: async url => opened.push(url)},
    };
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../../public/push-worker.js'), 'utf8'), {self, URL});
    return {listeners, notifications, opened};
}

async function dispatch(handler, event) {
    let completion;
    handler({...event, waitUntil: promise => { completion = promise; }});
    await completion;
}

test('push messages retain separate tags and restrict navigation', async () => {
    const {listeners, notifications} = worker();
    for (const [id, url] of [[1, '/dashboard/dispatcher'], [2, '/dashboard/leave-requests'], [3, '//evil.test']]) {
        await dispatch(listeners.push, {data: {json: () => ({id, url})}});
    }
    assert.equal(notifications[0].options.data.url, '/dashboard/dispatcher');
    assert.equal(notifications[1].options.data.url, '/dashboard/leave-requests');
    assert.notEqual(notifications[0].options.tag, notifications[1].options.tag);
    assert.equal(notifications[2].options.data.url, '/dashboard');
});

test('notification clicks recheck the destination', async () => {
    const {listeners, opened} = worker();
    let closed = false;
    await dispatch(listeners.notificationclick, {
        notification: {data: {url: 'https://evil.test'}, close: () => { closed = true; }},
    });
    assert.equal(closed, true);
    assert.deepEqual(opened, ['https://example.test/dashboard']);
});
