import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser = await chromium.launch({ headless: true, ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}) });
try {
    const page = await browser.newPage();
    const external = [];
    page.on('request', request => {
        if (!request.url().startsWith('http://127.0.0.1:5179') && !request.url().startsWith('blob:')) external.push(request.url());
    });
    await page.goto('http://127.0.0.1:5179/resources/js/lib/local-ocr.ts');
    const result = await page.evaluate(async () => {
        const { recognizeLocalImage, parseIdentityText } = await import('/resources/js/lib/local-ocr.ts');
        const canvas = document.createElement('canvas');
        canvas.width = 1000; canvas.height = 300;
        const ctx = canvas.getContext('2d');
        ctx.fillStyle = 'white'; ctx.fillRect(0, 0, 1000, 300);
        ctx.fillStyle = 'black'; ctx.font = 'bold 48px Arial';
        ctx.fillText('CITIZEN ID: TEST12345', 30, 90);
        ctx.fillText('FIRST NAME: NOVAL', 30, 160);
        const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
        const result = await recognizeLocalImage(new File([blob], 'qa.png', { type: 'image/png' }), 'eng', () => {});
        return { parsed: parseIdentityText(result.text), confidence: result.confidence };
    });
    if (result.parsed.citizen_id !== 'TEST12345' || external.length) throw new Error(JSON.stringify({ result, external }));
    console.log(JSON.stringify(result));
} finally { await browser.close(); }
