const copyButton = document.createElement('button');
copyButton.type = 'button';
copyButton.textContent = 'Kirim ke EMS2';
copyButton.style.cssText = 'position:fixed;bottom:24px;right:16px;z-index:9999;background:#a50038;color:white;padding:12px 16px;border:1px solid white;border-radius:24px;font:600 15px system-ui;cursor:pointer';
copyButton.addEventListener('click', e => { if (!e.isTrusted) return;
    copyMdt(async profile => {
        copyButton.disabled = true;
        copyButton.textContent = 'Menyimpan…';
        const result = await chrome.runtime.sendMessage({profile}).catch(() => null);
        copyButton.disabled = false;
        copyButton.textContent = 'Kirim ke EMS2';
        if (!result?.saved) alert(result?.error || 'Muat ulang tab MDT setelah memperbarui ekstensi.');
        else if (!result.filled) alert('Profil tersimpan, tetapi draf berubah. Cari kembali Citizen ID di Rekap Farmasi.');
    });
});
function updateButton() {
    copyButton.hidden = !/^\/profile\/[a-z0-9]{6,20}\/?$/i.test(location.pathname);
    if (!copyButton.isConnected) document.body.append(copyButton);
}
updateButton();
setInterval(updateButton, 1000);
