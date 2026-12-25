const pw = require(process.env.PW || "playwright-core");
const assert = require("node:assert/strict");
(async () => {
  const browser = await pw.chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    const origin = "https://cfx-nui-ems2-tablet";
    await p.route("https://nui-game-internal/**", (r) =>
      r.fulfill({
        contentType: "text/html",
        body: '<iframe width="1200" height="750" src="' + origin + '/index.html"></iframe>',
      }),
    );
    for (const file of ["index.html", "tablet.js"])
      await p.route(origin + "/" + file, (r) =>
        r.fulfill({ path: "deploy/fivem/ems2-tablet/" + file }),
      );
    await p.route("https://ems2-tablet/close", (r) =>
      r.fulfill({
        headers: {
          "Access-Control-Allow-Origin": origin,
          "Access-Control-Allow-Headers": "Content-Type",
        },
        json: { ok: true },
      }),
    );
    await p.goto("https://nui-game-internal/ui/root.html");
    const ui = p.frames().find((f) => f.url().startsWith(origin));
    const open = () =>
      ui.evaluate(() => {
        window.GetParentResourceName = () => "ems2-tablet";
        window.postMessage({ type: "ems2:visible", open: true }, location.origin);
      });
    await open();
    const login = ui.frameLocator("iframe").locator("input:visible").first();
    await login.waitFor({ timeout: 12000 });
    assert.equal(new URL(ui.childFrames()[0].url()).hostname, "roxwoodhospitalime.my.id");
    await ui.locator("#close").click();
    await ui.locator("main").waitFor({ state: "hidden", timeout: 3000 });
    await open();
    await login.waitFor({ timeout: 3000 });
    console.log("PASS nested NUI, live login, close and reopen");
  } finally {
    await browser.close();
  }
})();
