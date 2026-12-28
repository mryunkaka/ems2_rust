function readProfile(expectedCustomId) {
    if (location.origin !== 'https://mdt.imeroleplay.com') return;
    const id = location.pathname.match(/^\/profile\/([a-z0-9]{6,20})\/?$/i)?.[1].toUpperCase();
    if (!id) return;
    const visible = el => el.getClientRects().length && getComputedStyle(el).visibility === 'visible';
    const nodes = [...document.querySelectorAll('label,span,div,p,dt,strong')].filter(el => !el.children.length && visible(el));
    function field(label) {
        const labels = nodes.filter(el => el.textContent.trim().toLowerCase().replace(/:$/, '') === label);
        for (const el of labels) {
            const value = el.control || el.nextElementSibling || el.parentElement.querySelector('input');
            if (!value || !visible(value)) continue;
            const text = (value.value ?? value.innerText).trim();
            if (text && !/[\r\n]/.test(text) && !/^(?:—|-|unknown|n\/a|null)$/i.test(text)) return text;
        }
    }
    if (field('citizen id')?.toUpperCase() !== id || !field('name')) return;
    if (expectedCustomId) {
        const custom = field('custom cid (vvip)') || field('custom cid');
        if (custom?.toUpperCase() !== expectedCustomId) return;
    }
    const birthDate = field('date of birth')?.replace(/^(\d{4})-(\d{1,2})-(\d{1,2})$/,
        (_, year, month, day) => [year, month.padStart(2,'0'), day.padStart(2,'0')].join('-'));
    return {citizen_id:id, name:field('name'), birth_date:birthDate,
        phone_number:field('phone number'), gender:field('gender'), fingerprint:field('fingerprint'), job:field('job')};
}

async function save(profile, empty = false, origin = 'https://roxwoodhospitalime.my.id') {
    if (!['https://roxwoodhospitalime.my.id','https://ems2-rust.saijaan.my.id'].includes(origin) ||
        location.origin !== origin || !location.pathname.startsWith('/dashboard')) return 403;
    const page = document.querySelector('script[data-page="app"]');
    const props = page && JSON.parse(page.textContent).props;
    if (!props?.can_switch_hospital || Number(props.current_account?.id) !== 5 ||
        props.hospital !== 'roxwood' || !props.logout_csrf) return 403;
    const response = await fetch(empty ? '/dashboard/consumers/missing-profiles/check' : '/dashboard/consumers/mdt-profile', {
        method:'POST', redirect:'manual', headers:{'Content-Type':'application/json', Accept:'application/json',
            'X-CSRF-TOKEN':props.logout_csrf, 'X-EMS-Hospital':'roxwood'},
        body:JSON.stringify({...profile, unit:'roxwood'})
    });
    if (!response.ok) return response.status || 401;
    return (await response.json()).saved === true ? 200 : 500;
}


async function searchVisibleProfile(id) {
    if (location.origin !== 'https://mdt.imeroleplay.com') return false;
    const visible = e => e.getClientRects().length && getComputedStyle(e).visibility !== 'hidden';
    const find = (selector, text) => [...document.querySelectorAll(selector)]
        .find(e => visible(e) && e.innerText?.trim() === text);
    const pause = () => new Promise(resolve => setTimeout(resolve, 250));
    if (location.pathname !== '/profile-search') {
        const nav = find('a,button,span,div', 'Profiles');
        if (!nav) return false;
        nav.click();
    }
    for (let n=0; n<16 && !find('button','Search'); n++) await pause();
    if (location.pathname !== '/profile-search') return false;
    const option = [...document.querySelectorAll('select option')].find(o => o.textContent.trim() === 'By Citizen ID' && visible(o.parentElement));
    if (!option) return false;
    const select = option.parentElement;
    select.value = option.value;
    select.dispatchEvent(new Event('change',{bubbles:true}));
    await pause();
    const input = [...document.querySelectorAll('input')].find(el => visible(el) &&
        ['text','search'].includes(el.type) && Math.abs(el.getBoundingClientRect().top-select.getBoundingClientRect().top)<25);
    if (!input || select.value !== option.value) return false;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,id);
    input.dispatchEvent(new Event('input',{bubbles:true}));
    await pause();
    if (input.value !== id) return false;
    const button = find('button','Search');
    if (!button || button.disabled) return false;
    const empty = () => find('p,span,div,h3,h4', 'No results found');
    const previous = empty();
    const resultIds = () => [...document.body.innerText.matchAll(/\bID:\s*([A-Z0-9]{6,20})\b/gi)]
        .map(m => m[1].toUpperCase());
    const before = resultIds().join(',');
    let lastResults = '', stableSince = 0;
    let loading = false;
    const observer = new MutationObserver(records => {
        if (button.disabled || records.some(r => (r.target === button && r.attributeName === 'disabled') ||
            [...r.addedNodes].some(n => /^(searching|loading)[.….]*$/i.test(n.textContent?.trim())) ||
            [...r.removedNodes].some(n => n.textContent?.trim() === 'No results found'))) loading = true;
    });
    observer.observe(document.body,{subtree:true,childList:true,attributes:true,attributeFilter:['disabled']});
    try {
    button.click();
    const exact = new RegExp('\\bID:\\s*'+id+'\\b','i');
    const deadline = Date.now() + 6000;
    while (Date.now() < deadline) {
        await pause();
        if (input.value !== id || location.pathname !== '/profile-search') return false;
        const match = [...document.querySelectorAll('span,p,small,div,button,a')]
            .filter(el => visible(el) && exact.test(el.innerText) && el.innerText.length < 180).pop();
        if (match) { match.click(); return true; }
        const current = empty();
        const ids = resultIds();
        const signature = ids.join(',');
        if (signature !== lastResults) {
            lastResults = signature;
            stableSince = Date.now();
        }
        const custom = [...document.querySelectorAll('span,p,small,div,button,a')]
            .filter(el => visible(el) && el.innerText.length < 180)
            .map(el => [el, el.innerText.match(/\bID:\s*([A-Z0-9]{6,20})\s*\|\s*Custom CID:\s*([A-Z0-9]{6,20})(?=\s*(?:\||$))/i)])
            .filter(([,m]) => m && m[2].toUpperCase() === id);
        if (custom.length && ids.length === 1 && (loading || signature !== before) &&
            Date.now() - stableSince >= 1200 && !button.disabled && select.value === option.value &&
            !/load more|next page|show more|searching|loading|network error|unauthorized|rate limit/i.test(document.body.innerText)) {
            const [card, match] = custom.at(-1);
            if (match[1].toUpperCase() !== ids[0]) return false;
            card.click();
            return {canonical:ids[0]};
        }
        if (custom.length) continue;
        // MDT also returns substring hits. Never open a different citizen's card.
        const partialOnly = ids.length > 0 && signature !== before && Date.now() - stableSince >= 1200 &&
            ids.every(value => value !== id && value.includes(id)) &&
            !/load more|next page|show more|searching|loading|\bnext\b/i.test(document.body.innerText);
        const freshEmpty = current && !ids.length && (loading || !previous || !previous.isConnected);
        if ((freshEmpty || partialOnly) && Date.now() > deadline - 4500 && !button.disabled && select.value === option.value &&
            find('button','Search') && !/failed to fetch|network error|rate limit|try again|unauthorized/i.test(document.body.innerText)) return 'empty';
    }
    return false;
    } finally { observer.disconnect(); }
}
