"""Run with Playwright Chromium. All responses are local fixtures."""
from pathlib import Path
from playwright.sync_api import sync_playwright

source = (Path(__file__).resolve().parents[1]/'extensions/ems2-mdt/profile.js').read_text()
with sync_playwright() as pw:
    browser = pw.chromium.launch(headless=False)
    page = browser.new_page()
    page.route('**/*', lambda r: r.fulfill(content_type='text/html', body='''
        <select><option>By Citizen ID</option></select><input type=text>
        <button onclick="this.disabled=true; setTimeout(()=>{out.innerHTML=window.results;this.disabled=false},100)">Search</button>
        <section id="out"></section>'''))
    page.goto('https://mdt.imeroleplay.com/profile-search')
    page.add_script_tag(content=source)
    partial = '<div>ID: ABC12345 | Fingerprint: test</div>'
    for html, expected in [(partial,'empty'), (partial+'<div>ID: ABC1234</div>',True),
                           ('<p>No results found</p>','empty'), (partial+'Network error', False),
                           ('<div>ID: XYZ12345</div>', False)]:
        page.evaluate('h => {out.innerHTML=""; window.results=h}', html)
        actual = page.evaluate("searchVisibleProfile('ABC1234')")
        assert actual == expected, (html, actual)
    card = '<div>ID: XYZ12345 | Custom CID: ABC1234 | Fingerprint: test</div>'
    for html, expected in [(card, {'canonical':'XYZ12345'}), (card+card, False),
                           (card+'<div>ID: ABC1234</div>', True)]:
        page.evaluate('h => {out.innerHTML=""; window.results=h}', html)
        assert page.evaluate("searchVisibleProfile('ABC1234')") == expected
    page.evaluate("""() => {
        history.pushState({}, '', '/profile/XYZ12345');
        document.body.innerHTML = '<label>Citizen ID</label><span>XYZ12345</span>' +
            '<label>Custom CID (VVIP)</label><span>ABC1234</span><label>Name</label><span>Example</span>';
    }""")
    assert page.evaluate("readProfile('ABC1234').citizen_id") == 'XYZ12345'
    assert page.evaluate("readProfile('ABC1235')") is None
    page.evaluate("""document.body.insertAdjacentHTML('beforeend',
        '<label>Date of birth</label><span>2000-3-7</span>')""")
    assert page.evaluate("readProfile().birth_date") == '2000-03-07'
    browser.close()
