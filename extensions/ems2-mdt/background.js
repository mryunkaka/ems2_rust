const ems = 'https://roxwoodhospitalime.my.id';
const mdt = 'https://mdt.imeroleplay.com';
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
let busy = false;
let lastTick = 0;

async function claim() {
    if (location.origin !== 'https://roxwoodhospitalime.my.id' || !location.pathname.startsWith('/dashboard')) return;
    const page = document.querySelector('script[data-page="app"]');
    const props = page && JSON.parse(page.textContent).props;
    if (!props?.can_switch_hospital || Number(props.current_account?.id) !== 5 ||
        props.hospital !== 'roxwood' || !props.logout_csrf) return;
    const response = await fetch('/dashboard/consumers/mdt-next', {
        method:'POST', redirect:'manual', headers:{Accept:'application/json',
            'X-CSRF-TOKEN':props.logout_csrf, 'X-EMS-Hospital':'roxwood'}
    });
    if (response.ok) return response.json();
}

async function runIn(tabId, func, ...args) {
    const [frame] = await browser.scripting.executeScript({target:{tabId},func,args});
    return frame?.result;
}

function badge(text, title) {
    browser.action.setBadgeText({text});
    browser.action.setTitle({title});
}

async function processOne() {
    const tabs = await browser.tabs.query({url:ems+'/dashboard*',discarded:false});
    let source, request;
    for (const tab of tabs) {
        if (tab.incognito) continue;
        request = await runIn(tab.id, claim);
        if (request) { source = tab; break; }
    }
    if (!source) return badge('EMS','Masuk ke dashboard EMS2 sebagai Programmer Roxwood');
    const id = request.id;
    if (!id) return;
    if (!/^[A-Z0-9]{6,20}$/.test(id) || !/[A-Z]/.test(id)) return;
    const url = mdt+'/profile/'+id;
    const {workerId} = await browser.storage.session.get('workerId');
    const candidates = await browser.tabs.query({windowId:source.windowId,url:mdt+'/*',discarded:false});
    const worker = candidates.filter(t => t.cookieStoreId === source.cookieStoreId &&
        (t.url.startsWith(mdt+'/profile/') || t.url.startsWith(mdt+'/profile-search')))
        .sort((a,b) => Number(b.id === workerId) - Number(a.id === workerId) || b.lastAccessed - a.lastAccessed)[0];
    if (!worker) return badge('MDT','Masuk ke MDT dan buka satu halaman profil di Firefox VPS');
    await browser.storage.session.set({workerId:worker.id});
    const found = worker.url === url || await runIn(worker.id,searchVisibleProfile,id);
    if (found === 'empty') {
        const status = await runIn(source.id, save, {citizen_id:id,result:'empty'}, true);
        return status === 200 ? badge('', 'Tanpa hasil · menunggu Komdis') : badge('?', 'Belum tercatat');
    }
    if (!found) return badge('?','Periksa halaman Profiles di MDT');
    badge('…','Mencari profil di MDT');
    for (let i=0; i<10; i++) {
        await sleep(800);
        const tab = await browser.tabs.get(worker.id);
        if (tab.status !== 'complete') continue;
        if (tab.url === mdt+'/') return badge('MDT','Login manual MDT diperlukan');
        if (tab.url !== url) continue;
        const profile = await runIn(worker.id, readProfile);
        if (!profile || profile.citizen_id !== id) continue;
        // Pharmacy only needs these fields for eligibility.
        const {citizen_id,name,birth_date,gender} = profile;
        const status = await runIn(source.id, save, {citizen_id,name,birth_date,gender});
        return status === 200 ? badge('','MDT Roxwood aktif') : badge('EMS','Periksa sesi EMS2 Roxwood');
    }
    badge('?','Profil belum ditemukan atau belum selesai dimuat');
}

async function tick() {
    if (busy || Date.now() - lastTick < 2000) return;
    lastTick = Date.now();
    busy = true;
    try { await processOne(); }
    catch { badge('!','Periksa tab dan izin EMS2 serta MDT'); }
    finally { busy = false; }
}
browser.runtime.onMessage.addListener((message, sender) => {
    if (message === 'wake' && sender.id === browser.runtime.id && sender.url?.startsWith(ems+'/dashboard')) void tick();
});
browser.alarms.onAlarm.addListener(tick);
browser.alarms.create('keepQueueAvailable',{periodInMinutes:1});
setInterval(tick, 3000);
tick();
