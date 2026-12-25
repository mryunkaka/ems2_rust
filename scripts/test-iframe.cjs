const pw = require(process.env.PW || "playwright-core");
(async () => {
  const browser = await pw.chromium.launch({ executablePath: process.env.CHROME });
  try {
    for (const [host, src, allow] of [
      ["imeroleplay.com", "roxwoodhospitalime.my.id", true],
      ["mdt.imeroleplay.com", "roxwoodhospitalime.my.id", true],
      ["other.invalid", "roxwoodhospitalime.my.id", false],
    ]) {
      const p = await browser.newPage();
      await p.route("https://" + host + "/", (r) =>
        r.fulfill({
          contentType: "text/html",
          body: '<iframe src="https://' + src + '/"></iframe>',
        }),
      );
      let blocked = false;
      p.on("console", (m) => {
        if (/frame-ancestors|X-Frame-Options/i.test(m.text())) blocked = true;
      });
      await p.goto("https://" + host + "/", { waitUntil: "domcontentloaded" });
      const f = p.frames()[1];
      if (allow) await f.waitForSelector("input:visible", { timeout: 8500 }).catch(() => {});
      if (!allow) await p.waitForTimeout(1200);
      if (allow && src === "roxwoodhospitalime.my.id") {
        const [request] = await Promise.all([
          p.waitForRequest("**/login?frame_check=1", { timeout: 5000 }),
          f.evaluate(() =>
            fetch("/login?frame_check=1", { credentials: "include" }).then((r) => r.status),
          ),
        ]);
        const cookie = await request.headerValue("cookie");
        if (!cookie?.includes("ems2_rust_session=") || !cookie.includes("XSRF-TOKEN="))
          throw new Error("Cookie sesi iframe tidak terkirim di " + host);
      }
      const inputs = await f
        .locator("input:visible")
        .count()
        .catch(() => 0);
      console.log(host, src, f.url().split("?")[0], { inputs, blocked });
      if (allow ? !inputs || blocked : !blocked) process.exitCode = 1;
      await p.close();
    }
  } finally {
    await browser.close();
  }
})();
