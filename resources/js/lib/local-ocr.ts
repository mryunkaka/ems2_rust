import workerPath from 'tesseract.js/dist/worker.min.js?url';
import corePath from 'tesseract.js-core/tesseract-core-lstm.wasm.js?url';

export type OcrLanguage = 'eng' | 'ind';

export async function recognizeLocalImage(file: File, language: OcrLanguage, progress: (value: number) => void) {
    const { createWorker, PSM } = await import('tesseract.js');
    let pass = 0;
    const worker = await createWorker(language, 1, {
        workerPath,
        corePath,
        langPath: import.meta.env.DEV ? '/node_modules/@tesseract.js-data/' + language + '/4.0.0_best_int' : '/ocr-data',
        logger: message => {
            if (message.status === 'recognizing text') progress(Math.round((pass + message.progress) * 100 / 15));
        },
    });
    try {
        const { data } = await worker.recognize(file);
        const fallback = parseIdentityText(data.text);
        let bitmap: ImageBitmap | undefined;
        try {
            bitmap = await createImageBitmap(file);
            const parsed = await readCard(bitmap, fallback, PSM, async (crop, whitelist, mode) => {
                pass++;
                await worker.setParameters({tessedit_char_whitelist:whitelist, tessedit_pageseg_mode:mode});
                return (await worker.recognize(crop)).data.text.trim();
            });
            return {text:data.text, confidence:data.confidence, parsed, template:true};
        } catch {
            return {text:data.text, confidence:data.confidence, parsed:fallback, template:false};
        } finally {
            bitmap?.close();
        }
    } finally {
        await worker.terminate();
    }
}

export function parseIdentityText(text: string) {
    const field = (label: string) => {
        const match = text.match(new RegExp(`(?:^|\\n)\\s*(?:${label})[ \\t]*[:.\\-]?[ \\t]*([^\\n\\r]*)`, 'i'));
        if (!match) return '';
        if (match[1].trim()) return match[1].trim();
        const after = text.slice((match.index ?? 0) + match[0].length).trimStart();
        return after.split(/[\r\n]/)[0]?.trim() ?? '';
    };
    return {
        last_name: field('LAST\\s*NAME'),
        first_name: field('FIRST\\s*NAME|FST\\s*NAME'),
        dob: field('DOB|DATE\\s*OF\\s*BIRTH'),
        sex: field('SEX|GENDER'),
        nationality: field('NATIONALITY'),
        citizen_id: field('CITIZEN\\s*ID').toUpperCase().replace(/[^A-Z0-9]/g, ''),
    };
}

function cleanupLine(line:string) {
    return String(line || '')
        .replace(/[|]/g, 'I')
        .replace(/[“”"]/g, '')
        .replace(/\s+/g, ' ')
        .trim();
}

function titleCaseWords(value:string) {
    return String(value || '')
        .toLowerCase()
        .replace(/\b[a-z]/g, function(char) {
            return char.toUpperCase();
        });
}

function normalizeNameValue(value:string) {
    return titleCaseWords(
        String(value || '')
            .toUpperCase()
            .replace(/[^A-Z\s]/g, ' ')
            .replace(/\s+/g, ' ')
            .trim()
    );
}

function normalizeDobValue(value:string) {
    const sanitized = String(value || '')
        .replace(/[O]/gi, '0')
        .replace(/[Il]/g, '1');
    const match = sanitized.match(/(\d{4})\D?(\d{1,2})\D?(\d{1,2})/);
    if (!match) return '';

    const year = match[1];
    const month = String(match[2]).padStart(2, '0');
    const day = String(match[3]).padStart(2, '0');
    return `${year}-${month}-${day}`;
}

function normalizeSexValue(value:string) {
    const raw = String(value || '').toUpperCase();
    if (raw.includes('FEMALE')) return 'FEMALE';
    if (raw.includes('MALE')) return 'MALE';
    if (raw.includes('FE MALE') || raw.includes('FEMA') || raw.includes('FEMLE')) return 'FEMALE';
    if (raw.includes('MAE') || raw.includes('MAL') || raw.includes('MLE')) return 'MALE';
    if (raw === 'F') return 'FEMALE';
    if (raw === 'M') return 'MALE';
    return '';
}

function normalizeNationalityValue(value:string) {
    const raw = String(value || '').toUpperCase().replace(/[^A-Z]/g, '');
    if (!raw) return '';
    if (raw.includes('INDONESIA') || raw.includes('IDOONESIA') || raw.includes('INDONESIA')) {
        return 'INDONESIA';
    }
    if (raw.includes('JAPAN')) {
        return 'JAPAN';
    }
    return raw;
}

function normalizeCitizenIdValue(value:string) {
    let raw = String(value || '')
        .toUpperCase()
        .replace(/[^A-Z0-9]/g, '');

    if (!raw) return '';

    if (raw.startsWith('CITIZENID')) {
        raw = raw.replace(/^CITIZENID/, '');
    }

    raw = raw
        .replace(/O/g, '0')
        .replace(/I/g, '1')
        .replace(/L/g, '1');

    if (/^[A-Z][0-9].*[A-Z]$/.test(raw)) {
        raw = raw.slice(0, -1) + '6';
    }

    return raw;
}

function levenshteinDistance(a:string, b:string) {
    const left = a.slice(0,100);
    const right = b.slice(0,100);
    if (left === right) return 0;
    if (!left.length) return right.length;
    if (!right.length) return left.length;

    const matrix = Array.from({
        length: right.length + 1
    }, () => new Array<number>(left.length+1));

    for (let i = 0; i <= right.length; i++) matrix[i][0] = i;
    for (let j = 0; j <= left.length; j++) matrix[0][j] = j;

    for (let i = 1; i <= right.length; i++) {
        for (let j = 1; j <= left.length; j++) {
            const cost = right.charAt(i - 1) === left.charAt(j - 1) ? 0 : 1;
            matrix[i][j] = Math.min(
                matrix[i - 1][j] + 1,
                matrix[i][j - 1] + 1,
                matrix[i - 1][j - 1] + cost
            );
        }
    }

    return matrix[right.length][left.length];
}

function looksLikeSameName(left:string, right:string) {
    const a = normalizeNameValue(left).replace(/\s+/g, '');
    const b = normalizeNameValue(right).replace(/\s+/g, '');
    if (!a || !b) return false;
    return levenshteinDistance(a, b) <= 1;
}

function chooseBestNameCandidate(candidates:string[], avoidValue='') {
    const cleaned = candidates
        .map(normalizeNameValue)
        .filter(Boolean)
        .filter(function(value, index, arr) {
            return arr.indexOf(value) === index;
        })
        .filter(function(value:string) {
            return !avoidValue || !looksLikeSameName(value, avoidValue);
        })
        .sort(function(a:string, b:string) {
            return b.length - a.length;
        });

    return cleaned[0] || '';
}


type Rect = { x:number; y:number; w:number; h:number };
type Threshold = {low:number;high:number};
type Mode = import('tesseract.js').PSM;
type Variant = {rect:Rect;whitelist:string;psm:Mode;threshold?:Threshold};
function cropImageArea(image:ImageBitmap, rect:Rect, thresholdProfile?:Threshold) {
    const canvas = document.createElement('canvas');
    const sx = Math.max(0, Math.floor(image.width * rect.x));
    const sy = Math.max(0, Math.floor(image.height * rect.y));
    const sw = Math.max(1, Math.floor(image.width * rect.w));
    const sh = Math.max(1, Math.floor(image.height * rect.h));

    const scale = Math.min(3, 2400 / Math.max(sw,sh));
    canvas.width = Math.max(1,Math.round(sw * scale));
    canvas.height = Math.max(1,Math.round(sh * scale));

    const ctx = canvas.getContext('2d', {
        willReadFrequently: true
    });
    if (!ctx) throw new Error('Canvas tidak tersedia');
    ctx.drawImage(image, sx, sy, sw, sh, 0, 0, canvas.width, canvas.height);

    const imageData = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const data = imageData.data;
    const high = thresholdProfile && thresholdProfile.high ? thresholdProfile.high : 165;
    const low = thresholdProfile && thresholdProfile.low ? thresholdProfile.low : 120;

    for (let i = 0; i < data.length; i += 4) {
        const gray = Math.round((data[i] * 0.299) + (data[i + 1] * 0.587) + (data[i + 2] * 0.114));
        const value = gray > high ? 255 : gray < low ? 0 : gray;
        data[i] = value;
        data[i + 1] = value;
        data[i + 2] = value;
    }

    ctx.putImageData(imageData, 0, 0);
    return canvas;
}


async function readCard(image:ImageBitmap, fallbackParsed:ReturnType<typeof parseIdentityText>,
    PSM:typeof import('tesseract.js').PSM, recognize:(crop:HTMLCanvasElement,whitelist:string,mode:Mode)=>Promise<string>) {
    const read = (v:Variant) => recognize(cropImageArea(image,v.rect,v.threshold),v.whitelist,v.psm);
    async function variants(items:Variant[]) {
        const values:string[] = [];
        for (const item of items) values.push(await read(item));
        return values;
    }
    const fields = {
        last_name: [
            { rect: { x: 0.81, y: 0.20, w: 0.15, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
            { rect: { x: 0.80, y: 0.20, w: 0.16, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
        ],
        first_name: [
            { rect: { x: 0.81, y: 0.29, w: 0.15, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
            { rect: { x: 0.80, y: 0.29, w: 0.16, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
        ],
        dob: [
            { rect: { x: 0.79, y: 0.39, w: 0.18, h: 0.08 }, whitelist: '0123456789-', psm: PSM.SINGLE_WORD, threshold: { low: 100, high: 175 } },
            { rect: { x: 0.78, y: 0.39, w: 0.19, h: 0.08 }, whitelist: '0123456789-', psm: PSM.SINGLE_WORD, threshold: { low: 90, high: 180 } },
        ],
        sex: [
            { rect: { x: 0.83, y: 0.48, w: 0.13, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
            { rect: { x: 0.82, y: 0.48, w: 0.14, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
        ],
        nationality: [
            { rect: { x: 0.76, y: 0.57, w: 0.20, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
            { rect: { x: 0.75, y: 0.57, w: 0.21, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz', psm: PSM.SINGLE_WORD },
        ],
        citizen_id: [
            { rect: { x: 0.77, y: 0.70, w: 0.19, h: 0.09 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789', psm: PSM.SINGLE_WORD, threshold: { low: 95, high: 180 } },
            { rect: { x: 0.76, y: 0.70, w: 0.20, h: 0.09 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789', psm: PSM.SINGLE_WORD, threshold: { low: 85, high: 185 } },
        ],
        signature: { rect: { x: 0.10, y: 0.88, w: 0.34, h: 0.08 }, whitelist: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz ', psm: PSM.SINGLE_LINE, threshold: { low: 110, high: 185 } }
    };


    const lastNameCandidates = await variants(fields.last_name);
    const firstNameCandidates = await variants(fields.first_name);
    const dobCandidates = await variants(fields.dob);
    const sexCandidates = await variants(fields.sex);
    const nationalityCandidates = await variants(fields.nationality);
    const citizenCandidates = await variants(fields.citizen_id);
    const signatureRaw = await read(fields.signature);
    const column = await read({rect:{x:0.74,y:0.18,w:0.23,h:0.62},whitelist:'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-',psm:PSM.SINGLE_BLOCK,threshold:{low:95,high:185}});
    const valueColumnLines = column.split(/\r?\n/).map(cleanupLine).filter(Boolean);
    const signatureParts = normalizeNameValue(signatureRaw).split(' ').filter(Boolean);
    const signatureLastName = signatureParts[0] || '';
    const signatureFirstName = signatureParts[1] || '';
    const normalizedLastName = chooseBestNameCandidate([
        ...lastNameCandidates,
        signatureLastName,
        fallbackParsed.last_name,
    ]);
    let normalizedFirstName = chooseBestNameCandidate([
        ...firstNameCandidates,
        fallbackParsed.first_name,
    ], normalizedLastName);

    if (!normalizedFirstName && signatureFirstName) {
        normalizedFirstName = normalizeNameValue(signatureFirstName);
    }

    if (fallbackParsed.first_name && signatureFirstName) {
        const textFirst = normalizeNameValue(fallbackParsed.first_name);
        const signFirst = normalizeNameValue(signatureFirstName);
        if (textFirst.length >= 2 && signFirst.length >= 2) {
            const merged = signFirst.charAt(0) + textFirst.slice(1);
            if (!looksLikeSameName(merged, normalizedLastName)) {
                normalizedFirstName = merged;
            }
        }
    }

    const normalizedDob = dobCandidates
        .map(normalizeDobValue)
        .find(Boolean) || fallbackParsed.dob;
    const normalizedSex = sexCandidates
        .map(normalizeSexValue)
        .find(Boolean) || fallbackParsed.sex;
    const normalizedNationality = nationalityCandidates
        .map(normalizeNationalityValue)
        .find(Boolean) || fallbackParsed.nationality;
    const normalizedCitizenId = citizenCandidates
        .map(normalizeCitizenIdValue)
        .find(Boolean) || fallbackParsed.citizen_id;

    const columnMapped = valueColumnLines.length >= 5 ? {
        last_name: normalizeNameValue(valueColumnLines[0] || ''),
        first_name: normalizeNameValue(valueColumnLines[1] || ''),
        dob: normalizeDobValue(valueColumnLines[2] || ''),
        sex: normalizeSexValue(valueColumnLines[3] || ''),
        nationality: normalizeNationalityValue(valueColumnLines[4] || ''),
        citizen_id: normalizeCitizenIdValue(valueColumnLines[5] || ''),
    } : null;

    return {
        last_name: (columnMapped && columnMapped.last_name) || normalizedLastName || signatureLastName || fallbackParsed.last_name,
        first_name: (columnMapped && columnMapped.first_name) || normalizedFirstName || fallbackParsed.first_name || signatureFirstName,
        dob: (columnMapped && columnMapped.dob) || normalizedDob,
        sex: (columnMapped && columnMapped.sex) || normalizedSex,
        nationality: (columnMapped && columnMapped.nationality) || normalizedNationality,
        citizen_id: (columnMapped && columnMapped.citizen_id) || normalizedCitizenId,
    };
}
