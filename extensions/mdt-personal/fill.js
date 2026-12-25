chrome.runtime.onMessage.addListener(({text},sender,reply) => {
    if (sender.id !== chrome.runtime.id || location.pathname !== '/dashboard/pharmacy-summary') return;
    const input = document.querySelector('input[name="pharmacy-citizen-id"]');
    if (!input || input.matches(':disabled') || !input.getClientRects().length ||
        (input.value && input.value.trim().toUpperCase() !== text.split('|')[1])) return reply({filled:false});
    const data = new DataTransfer();
    data.setData('text/plain',text);
    const event = new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true});
    input.dispatchEvent(event);
    reply({filled:event.defaultPrevented});
});
