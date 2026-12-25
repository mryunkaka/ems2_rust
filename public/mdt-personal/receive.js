const fragment = location.hash.slice(1);
history.replaceState(null,'',location.pathname);
try {
    const text = decodeURIComponent(fragment);
    if (!/^EMS2-MDT\|[A-Z0-9]{6,20}\|[^|\r\n]{1,150}$/.test(text)) throw Error();
    sessionStorage.setItem('ems2-mdt-incoming',JSON.stringify({text,expires:Date.now()+120000}));
    location.replace('/dashboard/pharmacy-summary');
} catch {
    document.getElementById('status').textContent='Profil tidak dapat dimuat. Periksa Citizen ID dan izin penyimpanan browser.';
}
