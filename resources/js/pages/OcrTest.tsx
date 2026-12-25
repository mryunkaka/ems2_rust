import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { parseIdentityText, recognizeLocalImage, type OcrLanguage } from '@/lib/local-ocr';

export default function OcrTest({ enabled }: { enabled: boolean }) {
    const input = useRef<HTMLInputElement>(null);
    const [template,setTemplate] = useState<ReturnType<typeof parseIdentityText>|null>(null);
    const [raw,setRaw] = useState('');
    const [file, setFile] = useState<File | null>(null);
    const [preview, setPreview] = useState('');
    const [language, setLanguage] = useState<OcrLanguage>('eng');
    const [text, setText] = useState('');
    const [confidence, setConfidence] = useState<number | null>(null);
    const [progress, setProgress] = useState(0);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    useEffect(() => {
        if (!file) { setPreview(''); return; }
        const url = URL.createObjectURL(file);
        setPreview(url);
        return () => URL.revokeObjectURL(url);
    }, [file]);
    async function run() {
        if (!file || busy || !enabled) return;
        setTemplate(null); setText(''); setConfidence(null); setBusy(true); setProgress(0); setError('');
        try {
            const result = await recognizeLocalImage(file, language, setProgress);
            setTemplate(result.template ? result.parsed : null); setRaw(result.text); setText(result.text); setConfidence(result.confidence); setProgress(100);
        } catch {
            setError('OCR gagal dijalankan. Periksa gambar dan coba lagi.');
        } finally { setBusy(false); }
    }
    function reset() {
        if (input.current) input.current.value='';
        setTemplate(null); setRaw(''); setFile(null); setText(''); setConfidence(null); setProgress(0); setError('');
    }
    const parsed = text===raw && template ? template : parseIdentityText(text);
    const lines = text.split(/\r?\n/).filter(line=>line.trim()).length;
    return <><Head title="Tesseract OCR Test" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Tesseract OCR Test</h1>
            <p className="text-muted-foreground text-sm">Uji pembacaan gambar langsung di browser.</p></header>
        {!enabled && <p role="alert" className="text-destructive">Integrasi OCR dinonaktifkan administrator.</p>}
        <div className="grid gap-4 lg:grid-cols-2">
            <Card><CardContent><h2 className="font-semibold">Input Gambar</h2></CardContent><CardContent className="space-y-4">
                <label className="grid gap-2 text-sm">Pilih gambar<Input ref={input} type="file" accept="image/png,image/jpeg,image/webp" disabled={busy || !enabled}
                    onChange={e => { const next = e.target.files?.[0] ?? null; setText(''); setRaw(''); setTemplate(null); setProgress(0); setConfidence(null); setError(''); if (next && next.size > 8 * 1024 * 1024) { setError('Gambar maksimal 8 MB.'); setFile(null); e.target.value = ''; } else setFile(next); }} /></label>
                <label className="grid gap-2 text-sm">Bahasa OCR<FormSelect className={nativeSelectClass()} value={language} disabled={busy}
                    onValueChange={selectedValue => setLanguage(selectedValue as OcrLanguage)}><option value="eng">English</option><option value="ind">Indonesia</option></FormSelect></label>
                {preview && <img src={preview} alt="Pratinjau gambar" className="max-h-80 w-full rounded-lg object-contain" />}
                <div className="flex flex-wrap gap-2"><Button disabled={!file || busy || !enabled} onClick={run}>{busy ? 'Memindai…' : 'Jalankan OCR'}</Button>
                    <Button variant="outline" disabled={busy} onClick={reset}>Reset hasil</Button></div>
                {busy && <progress className="w-full" value={progress} max={100} aria-label="Progres OCR" />}
                {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
            </CardContent></Card>
            <Card><CardContent><h2 className="font-semibold">Hasil OCR</h2></CardContent><CardContent className="space-y-4">
                <p className="text-muted-foreground text-sm">Confidence: {confidence === null ? '—' : `${confidence.toFixed(2)}%`} · {lines} baris</p>
                <p role="status" className="text-sm">{busy ? 'Memindai gambar dan area kartu '+progress+'%' :
                    confidence===null ? 'Belum diproses' : template && text===raw ? 'Selesai membaca area kartu. Cocokkan kembali nama dan Citizen ID dengan foto.' : 'Menggunakan hasil pembacaan teks.'}</p>
                <div className="grid gap-3 sm:grid-cols-2">{Object.entries(parsed).map(([key, value]) =>
                    <div key={key} className="border-border rounded-lg border p-3"><p className="text-muted-foreground text-xs">{key.replaceAll('_', ' ')}</p><p className="break-words font-medium">{value || '—'}</p></div>)}</div>
                <label className="grid gap-2 text-sm">Teks hasil<Textarea disabled={busy} className="min-h-48" value={text} onChange={e => setText(e.target.value)} /></label>
                {text!==raw && raw && <Button variant="outline" disabled={busy} onClick={()=>setText(raw)}>Pulihkan hasil pemindaian</Button>}
            </CardContent></Card>
        </div>
    </main></AppShell></>;
}
