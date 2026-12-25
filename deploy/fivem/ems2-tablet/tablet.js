const panel = document.querySelector('main');
const frame = document.querySelector('iframe');
window.addEventListener('message', event => {
    if (event.source === frame.contentWindow || event.data?.type !== 'ems2:visible') return;
    panel.hidden = !event.data.open;
    if (!panel.hidden && !frame.hasAttribute('src')) {
        frame.src = 'https://roxwoodhospitalime.my.id/hospital/roxwood/dashboard';
    }
});
document.querySelector('#close').onclick = async () => {
    const response = await fetch('https://' + GetParentResourceName() + '/close', {
        method: 'POST', headers: {'Content-Type':'application/json'}, body: '{}'
    });
    if (response.ok) panel.hidden = true;
};
