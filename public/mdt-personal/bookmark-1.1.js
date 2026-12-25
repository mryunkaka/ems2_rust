function copyMdt(send) {
    if (location.origin !== 'https://mdt.imeroleplay.com') return;
    const id = location.pathname.match(/^\/profile\/([a-z0-9]{6,20})\/?$/i)?.[1].toUpperCase();
    if (!id) return alert('Buka profil karakter MDT terlebih dulu.');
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
    if (field('citizen id')?.toUpperCase() !== id || !field('name')) return alert('Profil belum siap atau Citizen ID tidak cocok.');
    const name = field('name');
    if (name.length > 150 || name.includes('|')) return alert('Nama tidak bisa disalin.');
    const profile = {citizen_id:id, name, birth_date:field('date of birth'), gender:field('gender')};
    if (send) return send(profile);
    const origin = 'https://roxwoodhospitalime.my.id';
    const tab = window.open(origin+'/dashboard/pharmacy-summary#mdt-personal','_blank');
    if (!tab) return alert('Izinkan pop-up dari MDT untuk membuka Rekap Farmasi.');
    const receive = e => {
        if (e.source !== tab || e.origin !== origin || e.data !== 'ems2-ready') return;
        window.removeEventListener('message', receive);
        tab.postMessage({type:'ems2-mdt',profile},origin);
    };
    window.addEventListener('message', receive);
    setTimeout(() => window.removeEventListener('message', receive), 60000);
}

const code = document.querySelector('#code');
code.value = 'javascript:void(' + encodeURIComponent('('+copyMdt.toString()+')()') + ')';
document.querySelector('#copy').onclick = async () => {
    const status = document.querySelector('#status');
    try { await navigator.clipboard.writeText(code.value); status.textContent='Kode disalin. Tempel di alamat bookmark.'; }
    catch { code.select(); status.textContent='Pilih dan salin kode di bawah secara manual.'; }
};
