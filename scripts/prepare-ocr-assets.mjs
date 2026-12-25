import { mkdir, copyFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const output = new URL('../public/ocr-data/', import.meta.url);
await mkdir(output, { recursive: true });
for (const language of ['eng', 'ind']) {
    const source = new URL(`../node_modules/@tesseract.js-data/${language}/4.0.0_best_int/${language}.traineddata.gz`, import.meta.url);
    await copyFile(fileURLToPath(source), fileURLToPath(new URL(`${language}.traineddata.gz`, output)));
}
