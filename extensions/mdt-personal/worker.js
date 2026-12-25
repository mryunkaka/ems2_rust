const pharmacy = 'https://roxwoodhospitalime.my.id/dashboard/pharmacy-summary';

async function inspectForm(id, profile) {
    if (location.origin !== 'https://roxwoodhospitalime.my.id' || location.pathname !== '/dashboard/pharmacy-summary') return;
    const input = document.querySelector('input[name="pharmacy-citizen-id"][data-mdt-ready="true"]');
    if (!input || input.matches(':disabled') || !input.getClientRects().length) return;
    const current = input.value.trim().toUpperCase();
    if (current && current !== id) return;
    if (!profile) return current ? 'match' : 'empty';
    const unit = input.dataset.mdtUnit;
    if (!['roxwood','alta'].includes(unit)) return {error:'Muat ulang Rekap Farmasi untuk memakai versi terbaru.'};
    const csrf = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN='))?.slice(11);
    if (!csrf) return {error:'Sesi EMS2 tidak tersedia. Login kembali ke EMS2.'};
    const response = await fetch('/dashboard/pharmacy-summary/mdt-personal?unit='+unit,{
        method:'POST',credentials:'same-origin',redirect:'manual',signal:AbortSignal.timeout(20000),
        headers:{Accept:'application/json','Content-Type':'application/json','X-EMS-Hospital':unit,'X-XSRF-TOKEN':decodeURIComponent(csrf)},
        body:JSON.stringify({unit,citizen_id:id,name:profile.name,gender:profile.gender,birth_date:profile.birth_date})
    });
    const errors = {0:'Login ulang EMS2.',401:'Login ulang EMS2.',403:'Periksa unit dan izin farmasi akun EMS2.',419:'Muat ulang sesi EMS2.',422:'Periksa format ID, tanggal lahir, dan nama di MDT.',429:'Tunggu satu menit sebelum mengirim lagi.'};
    if (!response.ok) return {error:'EMS2 ('+response.status+'). '+(errors[response.status] || 'Penyimpanan gagal.')};
    if ((await response.json()).saved !== true) return {error:'Server belum mengonfirmasi penyimpanan.'};
    if (!input.isConnected || (input.value && input.value.trim().toUpperCase() !== id)) return {saved:true};
    window.dispatchEvent(new CustomEvent('ems2-mdt-stored',{detail:JSON.stringify({id,name:profile.name})}));
    for (let i=0;i<20;i++) {
        const status=document.querySelector('[data-mdt-received="'+id+'"]');
        if (status?.textContent.includes('tersimpan') && status.dataset.mdtName===profile.name) return {saved:true,filled:true};
        await new Promise(resolve=>setTimeout(resolve,75));
    }
    return {saved:true};
}

async function deliver(sender,id,profile) {
    const tabs = await chrome.tabs.query({url:pharmacy+'*',windowId:sender.tab.windowId});
    const inspect = async (tab,payload) => {
        const [frame] = await chrome.scripting.executeScript({world:'MAIN',target:{tabId:tab.id},func:inspectForm,args:[id,payload]});
        return frame?.result;
    };
    const choices = await Promise.all(tabs.filter(t => !t.discarded).map(async tab => {
        const type = await inspect(tab,null).catch(()=>null);
        return {tab,score:type==='match'?2:type==='empty'?1:0};
    }));
    const [best]=choices.sort((a,b)=>b.score-a.score || b.tab.lastAccessed-a.tab.lastAccessed);
    let target=best?.score ? best.tab : null;
    if (!target) {
        target=await chrome.tabs.create({windowId:sender.tab.windowId,url:'about:blank',active:true});
        await chrome.tabs.update(target.id,{url:pharmacy});
        for(let i=0;i<40;i++) {
            await new Promise(resolve=>setTimeout(resolve,500));
            if(await inspect(target,null).catch(()=>null)) break;
        }
    }
    await chrome.tabs.update(target.id,{active:true});
    return await inspect(target,profile) || {error:'Formulir belum siap. Login ke EMS2 dan periksa draf.'};
}

chrome.runtime.onMessage.addListener(({profile},sender,reply)=>{
    if(!sender.tab || sender.frameId!==0 || !profile) return;
    const match=sender.url?.match(/^https:\/\/mdt\.imeroleplay\.com\/profile\/([a-z0-9]{6,20})\/?(?:[?#].*)?$/i);
    if(!match || profile.citizen_id!==match[1].toUpperCase()) return;
    deliver(sender,profile.citizen_id,profile).then(reply,()=>reply({error:'Periksa koneksi dan izin ekstensi untuk situs EMS2.'}));
    return true;
});
