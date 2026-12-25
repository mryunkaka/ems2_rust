const { chromium } = require(process.env.PW || "playwright-core");
const assert = require("node:assert/strict");
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    for (const [host, ref, ok] of [
      ["cfx-nui-ime-tablet", "origin", true],
      ["cfx-nui-lb-tablet", "no-referrer", true],
      ["cfx-nui-test.evil.invalid", "origin", false],
    ]) {
      const p = await browser.newPage();
      const root = "https://nui-game-internal/";
      await p.route(root, (r) =>
        r.fulfill({
          contentType: "text/html",
          body: '<iframe src="https://' + host + '/"></iframe>',
        }),
      );
      await p.route("https://" + host + "/", (r) =>
        r.fulfill({
          contentType: "text/html",
          body:
            '<iframe referrerpolicy="' + ref + '" src="https://roxwoodhospitalime.my.id/"></iframe>',
        }),
      );
      let blocked = false;
      p.on("console", (m) => {
        if (/frame-ancestors|X-Frame-Options/i.test(m.text())) blocked = true;
      });
      await p.goto(root);
      const f = p.frames().at(-1);
      if (ok) {
        await f.locator("input:visible").first().waitFor({ timeout: 9500 });
        assert.equal(new URL(f.url()).pathname, "/login");
        await f.evaluate(() => location.reload()).catch(() => {});
        await f.waitForLoadState("load");
        await f.locator("input:visible").first().waitFor({ timeout: 9500 });
        assert(!blocked);
      } else {
        await p.waitForTimeout(1000);
        assert(blocked);
      }
      console.log("PASS", host, ref, ok ? "loaded" : "denied");
      await p.close();
    }
  } finally {
    await browser.close();
  }
})();
