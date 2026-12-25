const pw = require(process.env.PW || "playwright-core"),
  fs = require("fs"),
  assert = require("node:assert/strict");
const origin = "https://roxwoodhospitalime.my.id",
  path = "/dashboard/pharmacy-summary",
  mdt = "https://mdt.imeroleplay.com/profile/QA765432";
const app = JSON.parse(fs.readFileSync("public/build/manifest.json"))["resources/js/app.tsx"];
const summary = { transaction_count: 0, total_revenue: 0, item_count: 0, estimated_bonus: 0 };
const props = {
  summary,
  today_summary: summary,
  current_account: { id: 99, name: "QA", role: "Staff", unit: "roxwood" },
  hospital: "roxwood",
  unit: "roxwood",
  can_operate_unit: true,
  medics: [],
  packages: [],
  top_consumers: [],
  birthdays: [],
  work_anniversaries: [],
  transactions: [],
  form_packages: [],
  activities: [],
  online_medics: { max_online_medics: 10, medics: [], current_status: "online" },
  range: "today",
  search: "",
  from: "",
  to: "",
  server_now_ms: Date.now(),
  errors: {},
  navigation_access: { hidden: [] },
};
const html = `<html><head><meta name="viewport" content="width=device-width,initial-scale=1">${(app.css || []).map((css) => '<link rel="stylesheet" href="/build/' + css + '">').join("")}<script type="module" src="/build/${app.file}"></script></head><body><div id="app"></div><script data-page="app" type="application/json">${JSON.stringify({ component: "PharmacySummary", props, url: path, version: "1" })}</script></body></html>`;
const input = "input[name=pharmacy-citizen-id]",
  received = '[data-mdt-received="QA765432"]';
async function setup(b) {
  await b.addCookies([{url:origin,name:"XSRF-TOKEN",value:"fixture"}]);
  b.setDefaultTimeout(5500);
  b.on("page", (p) => {
    p.on("pageerror", (e) => console.log("page error", e.message.slice(0, 110)));
    p.on("dialog", (d) => d.accept());
  });
  await b.route("**/*", (r) => {
    const url = new URL(r.request().url()),
      p = url.pathname;
    if (url.origin === origin && p === path)
      return r.fulfill({ contentType: "text/html", body: html });
    if (url.origin === origin && /^\/(build|mdt-personal)\//.test(p))
      return r.fulfill({ path: "public" + p });
    if (url.href === mdt)
      return r.fulfill({
        contentType: "text/html",
        body: "<label>Citizen ID</label><div>QA765432</div><label>Name</label><div>Test Profile</div><label>Gender</label><div>Male</div><label>Date of birth</label><div>2000-01-31</div>",
      });
    if (p.endsWith("/mdt-personal")) {
      assert.equal(r.request().method(), "POST");
      assert.deepEqual(r.request().postDataJSON(), {
        unit: "roxwood",
        citizen_id: "QA765432",
        name: "Test Profile",
        birth_date: "2000-01-31",
        gender: "Male",
      });
      return r.fulfill({ json: { saved: true } });
    }
    if (p.endsWith("/eligibility"))
      return r.fulfill({ json: { eligible: false, mdt_status: "unavailable" } });
    if (p.endsWith("/buyers")) return r.fulfill({ json: [] });
    return r.fulfill({ status: 404, body: "" });
  });
}
async function verify(p) {
  await p.locator(received).waitFor();
  assert.equal(await p.inputValue(input), "QA765432");
  assert.match(await p.locator(received).innerText(), /tersimpan.*Test Profile/);
  await p.reload();
  await p.locator(received).waitFor();
}
async function desktop() {
  const ext = process.env.MDT_EXTENSION_DIR || process.cwd() + "/extensions/mdt-personal";
  const b = await pw.chromium.launchPersistentContext("", {
    executablePath: process.env.CHROME,
    ignoreDefaultArgs: ["--disable-extensions"],
    headless: true,
    args: ["--disable-extensions-except=" + ext, "--load-extension=" + ext],
  });
  try {
    await setup(b);
    const ems = await b.newPage();
    await ems.goto(origin + path);
    await ems.fill(input, "QA765432");
    const blank = await b.newPage();
    await blank.goto(origin + path);
    await blank.locator(input).waitFor();
    const m = await b.newPage();
    await m.goto(mdt);
    await m.getByText("Kirim ke EMS2").click();
    await verify(ems);
    assert.equal(await blank.inputValue(input), "");
    console.log("PASS matching draft, multiple tabs, reload");
    await ems.fill(input, "DIFF0002");
    await m.bringToFront();
    await m.getByText("Kirim ke EMS2").click();
    await verify(blank);
    assert.equal(await ems.inputValue(input), "DIFF0002");
    console.log("PASS blank tab, conflicting draft unchanged");
    await blank.close();
    const fallback = b.waitForEvent("page");
    await m.bringToFront();
    await m.getByText("Kirim ke EMS2").click();
    await verify(await fallback);
    assert.equal(m.url(), mdt);
    assert.equal(await ems.inputValue(input), "DIFF0002");
    console.log("PASS fallback to new form");
  } finally {
    await b.close();
  }
}
async function mobile(engine, width, height) {
  const browser = await pw[engine].launch(
    engine === "chromium"
      ? { executablePath: process.env.CHROME }
      : { executablePath: process.env.WEBKIT_PATH },
  );
  try {
    const b = await browser.newContext({
      viewport: { width, height },
      isMobile: true,
      hasTouch: true,
    });
    await setup(b);
    const p = await b.newPage();
    await p.goto(origin + "/mdt-personal/index.html");
    const code = await p.inputValue("#code");
    await p.goto(mdt);
    const newPage = b.waitForEvent("page");
    await p.evaluate((code) => {
      location.href = code;
    }, code);
    await verify(await newPage);
    assert.equal(p.url(), mdt);
    console.log("PASS", engine, width, height);
  } finally {
    await browser.close();
  }
}
(async () => {
  if (!process.env.MOBILE) await desktop();
  for (const [e, w, h] of [
    ["chromium", 360, 800],
    ["chromium", 800, 1280],
    ["webkit", 390, 844],
    ["webkit", 820, 1180],
  ])
    await mobile(e, w, h);
})().catch((e) => {
  console.error(e.message.slice(0, 750));
  process.exitCode = 1;
});
