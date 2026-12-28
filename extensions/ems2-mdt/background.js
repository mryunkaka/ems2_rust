const ems = 'https://roxwoodhospitalime.my.id';
const staging = 'https://ems2-rust.saijaan.my.id';
const sites = [ems, staging];
const mdt = 'https://mdt.imeroleplay.com';
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
let busy = false;
let lastTick = 0;

async function claim(origin) {
    if (location.origin !== origin || !location.pathname.startsWith('/dashboard')) return;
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
    let source, request, origin;
    for (const site of sites) {
        const tabs = await browser.tabs.query({url:site+'/dashboard*'});
        for (const tab of tabs) {
            if (tab.incognito || !tab.url?.startsWith(site+'/dashboard')) continue;
            if (tab.discarded) {
                if (new URL(tab.url).pathname === '/dashboard/consumers/missing-profiles') await browser.tabs.reload(tab.id);
                continue;
            }
            const job = await runIn(tab.id, claim, site).catch(() => null);
            if (!job) continue;
            if (job.id) { source = tab; request = job; origin = site; }
            break;
        }
        if (source) break;
    }
    if (!source) return;
    const id = request.id;
    if (!id) return;
    if (!/^[A-Z0-9]{6,20}$/.test(id) || !/[A-Z]/.test(id)) return;
    const url = mdt+'/profile/'+id;
    const {workerId} = await browser.storage.session.get('workerId');
    const candidates = await browser.tabs.query({windowId:source.windowId,url:mdt+'/*'});
    const worker = candidates.filter(t => t.cookieStoreId === source.cookieStoreId &&
        (t.url.startsWith(mdt+'/profile/') || t.url.startsWith(mdt+'/profile-search')))
        .sort((a,b) => Number(a.discarded) - Number(b.discarded) ||
            Number(b.id === workerId) - Number(a.id === workerId) || b.lastAccessed - a.lastAccessed)[0];
    if (!worker) return badge('MDT','Masuk ke MDT dan buka satu halaman profil di Firefox VPS');
    await browser.storage.session.set({workerId:worker.id});
    if (worker.discarded) {
        await browser.tabs.reload(worker.id);
        for (let i=0; i<10; i++) {
            await sleep(800);
            const current = await browser.tabs.get(worker.id);
            if (current.discarded || current.status !== 'complete') continue;
            if (current.url !== worker.url) return badge('MDT','Periksa login MDT di Firefox');
            break;
        }
    }
    const found = worker.url === url || await runIn(worker.id,searchVisibleProfile,id);
    if (found === 'empty') {
        const status = await runIn(source.id, save, {citizen_id:id,result:'empty'}, true, origin);
        return status === 200 ? badge('', 'Tanpa hasil · menunggu Komdis') : badge('?', 'Belum tercatat');
    }
    if (!found) return badge('?','Periksa halaman Profiles di MDT');
    const canonical = found.canonical || id;
    if (!/^[A-Z0-9]{6,20}$/.test(canonical)) return;
    badge('…','Mencari profil di MDT');
    for (let i=0; i<10; i++) {
        await sleep(800);
        const tab = await browser.tabs.get(worker.id);
        if (tab.status !== 'complete') continue;
        if (tab.url === mdt+'/') return badge('MDT','Login manual MDT diperlukan');
        if (tab.url !== mdt+'/profile/'+canonical) continue;
        const profile = await runIn(worker.id, readProfile, canonical === id ? null : id);
        if (!profile || profile.citizen_id !== canonical) continue;
        // Pharmacy only needs these fields for eligibility.
        const {name,birth_date,gender} = profile;
        const status = await runIn(source.id, save, {citizen_id:id,name,birth_date,gender}, false, origin);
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
async function restoreWorkspace() {
    // Wait for Firefox to restore the previous session before opening missing tabs.
    await sleep(5000);
    const windows = (await browser.windows.getAll({windowTypes:['normal']})).filter(w => !w.incognito);
    if (!windows.length) return;
    const tabs = (await browser.tabs.query({url:[ems+'/*',staging+'/*',mdt+'/*']}))
        .filter(t => !t.incognito && windows.some(w => w.id === t.windowId));
    const source = tabs.find(t => t.url.startsWith(ems+'/dashboard')) ||
        tabs.find(t => t.url.startsWith(ems+'/login'));
    const target = source || tabs.find(t => t.url.startsWith(mdt+'/'));
    const windowId = target?.windowId ?? windows[0].id;
    const open = url => browser.tabs.create({windowId, url, active:false});
    if (!source) await open(ems+'/dashboard/consumers/missing-profiles');
    const testTab = tabs.find(t => t.url.startsWith(staging+'/dashboard') || t.url.startsWith(staging+'/login'));
    if (!testTab) await open(staging+'/dashboard/consumers/missing-profiles');
    else if (testTab.discarded) await browser.tabs.reload(testTab.id);
    const worker = tabs.find(t => t.windowId === windowId && t.url.startsWith(mdt+'/') &&
        (t.url.startsWith(mdt+'/profile/') || t.url.startsWith(mdt+'/profile-search')));
    if (!worker) await open(mdt+'/profile-search');
    else if (worker.discarded) await browser.tabs.reload(worker.id);
    if (source?.discarded) await browser.tabs.reload(source.id);
    await tick();
}

browser.runtime.onStartup.addListener(restoreWorkspace);
browser.runtime.onMessage.addListener((message, sender) => {
    if (message === 'wake' && sender.id === browser.runtime.id && sites.some(site => sender.url?.startsWith(site+'/dashboard'))) void tick();
});
browser.alarms.onAlarm.addListener(tick);
browser.alarms.create('keepQueueAvailable',{periodInMinutes:1});
setInterval(tick, 3000);
tick();
