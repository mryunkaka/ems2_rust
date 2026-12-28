const vm = require('node:vm'),
    assert = require('node:assert/strict'),
    fs = require('node:fs');
const code = fs.readFileSync(require('node:path').join(__dirname, '../extensions/ems2-mdt/background.js'), 'utf8');
const ems = 'https://roxwoodhospitalime.my.id/dashboard/consumers/missing-profiles',
    staging = 'https://ems2-rust.saijaan.my.id/dashboard/consumers/missing-profiles',
    mdt = 'https://mdt.imeroleplay.com/profile-search';
const tab = (url, id, discarded = false) => ({ id, url, windowId: 2, discarded });
async function run(tabs, privateOnly = false) {
    const created = [],
        reloaded = [];
    let start;
    const noop = () => {};
    const browser = {
        windows: { getAll: async () => [{ id: 2, incognito: privateOnly }] },
        tabs: {
            query: async () => tabs,
            create: async (t) => created.push(t),
            reload: async (id) => {
                tabs.find((t) => t.id === id).discarded = false;
                reloaded.push(id);
            },
        },
        runtime: { onStartup: { addListener: (f) => (start = f) }, onMessage: { addListener: noop } },
        alarms: { onAlarm: { addListener: noop }, create: noop },
        action: { setBadgeText: noop, setTitle: noop },
    };
    vm.runInNewContext(code, { browser, setTimeout: (f) => f(), setInterval: noop, URL });
    await new Promise((resolve) => setImmediate(resolve));
    await start();
    assert(created.every((t) => t.windowId === 2 && !t.active));
    return [created.map((t) => t.url), reloaded];
}
(async () => {
    assert.deepEqual(await run([]), [[ems, staging, mdt], []]);
    assert.deepEqual(await run([], true), [[], []]);
    assert.deepEqual(await run([tab(ems, 1), tab(mdt, 2)]), [[staging], []]);
    assert.deepEqual(await run([tab(ems, 1, true), tab(mdt, 2, true)]), [[staging], [1, 2]]);
    assert.deepEqual(await run([tab(mdt, 2)]), [[ems, staging], []]);
    assert.deepEqual(await run([tab(ems, 1)]), [[staging, mdt], []]);
    console.log('6/6 startup tests passed');
})();
