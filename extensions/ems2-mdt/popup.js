const statusLine = document.querySelector('p');
const button = document.querySelector('button');
const host = 'https://roxwoodhospitalime.my.id';

async function start() {
    const [tab] = await browser.tabs.query({active:true,currentWindow:true});
    if (!tab.url?.startsWith('https://mdt.imeroleplay.com/profile/')) throw Error('Buka satu profil di MDT terlebih dahulu.');
    const [{result:profile}] = await browser.scripting.executeScript({target:{tabId:tab.id},func:readProfile});
    if (!profile) throw Error('Nama atau Citizen ID tidak cocok. Tunggu profil selesai dimuat lalu buka ulang ekstensi.');
    const fields = {citizen_id:'Citizen ID',name:'Nama',birth_date:'Tanggal lahir',phone_number:'Telepon',gender:'Jenis kelamin',fingerprint:'Sidik jari',job:'Pekerjaan'};
    for (const [key,label] of Object.entries(fields)) {
        const dt = document.createElement('dt'), dd = document.createElement('dd');
        dt.textContent = label;
        dd.textContent = profile[key] || '—';
        document.querySelector('dl').append(dt,dd);
    }
    statusLine.textContent = 'Periksa profil sebelum mengirim. Kolom kosong akan mempertahankan data lama.';
    button.hidden = false;
    button.onclick = async () => {
        button.disabled = true;
        statusLine.textContent = 'Menyimpan…';
        try {
            const tabs = await browser.tabs.query({url:host+'/dashboard*',currentWindow:true});
            const target = tabs.find(t => t.cookieStoreId === tab.cookieStoreId);
            if (!target) throw Error('Buka dashboard EMS2 Rust di jendela yang sama dan izinkan akses situs EMS2 pada ekstensi.');
            const [{result:code}] = await browser.scripting.executeScript({target:{tabId:target.id},func:save,args:[profile]});
            if (code !== 200) throw Error(code === 422 ? 'Periksa format profil MDT.' :
                'Gagal ('+code+'). Muat ulang dashboard sebagai Programmer Roxwood dengan unit Roxwood aktif.');
            statusLine.textContent = 'Profil tersimpan. Kembali ke Rekap Farmasi untuk memeriksa Citizen ID.';
            button.hidden = true;
        } catch (error) {
            statusLine.textContent = error.message;
            button.disabled = false;
        }
    };
}
start().catch(error => {statusLine.textContent = error.message;});
