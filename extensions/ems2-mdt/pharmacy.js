const page = document.querySelector('script[data-page="app"]');
const props = page && JSON.parse(page.textContent).props;
if (props?.hospital === 'roxwood' && props.can_switch_hospital && Number(props.current_account?.id) === 5) {
    // Firefox can suspend a nonpersistent background page while the VPS tab is idle.
    setInterval(() => browser.runtime.sendMessage('wake').catch(() => {}), 10000);
}
