import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { IdentityPhotoPreview } from '@/components/identity-photo-preview';
import { discardDraft, restoreDraft, saveDraft } from '@/lib/identity-draft';
import { usePage, useForm } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { csrfHeaders } from '@/lib/csrf';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';


type Fields = { citizen_id:string; first_name:string; last_name:string; dob:string; sex:string; nationality:string; change_reason:string; image:File | null };
type Scan = { citizen_id:string | null; first_name:string | null; last_name:string | null; dob:string | null; sex:string | null; nationality:string | null };
type Identity = { id:number; citizen_id:string; first_name:string; last_name:string; dob:string | null; sex:string | null; nationality:string | null;
    versions:{id:number; created_at:string; reason:string | null}[] };

export function IdentityScannerForm({ onUse, initialImage, onSaving }: {
    onUse?: (citizen: string) => void;
    initialImage?: File | null;
    onSaving?: (saving: boolean) => void;
}) {
    const [saving, setSaving] = useState(false);
    const [saveError, setSaveError] = useState('');
    const initial = useRef(initialImage);
    const form = useForm<Fields>({ citizen_id:'',first_name:'',last_name:'',dob:'',sex:'',nationality:'',change_reason:'Daftar Baru',image:null });
    const [busy,setBusy] = useState(false);
    const manualInput = useRef<HTMLInputElement>(null);
    const scanRequest = useRef<AbortController | null>(null);
    const [dragging, setDragging] = useState(false);
    const [customReason,setCustomReason] = useState('');
    const [reasonError,setReasonError] = useState('');
    const fileInput = useRef<HTMLInputElement>(null);
    const cameraInput = useRef<HTMLInputElement>(null);
    const [error,setError] = useState('');
    const [existing,setExisting] = useState<Identity | null>(null);
    const [reuseMessage,setReuseMessage] = useState('');
    const [ocrStatus,setOcrStatus] = useState<'checking' | 'ready' | 'unavailable'>('checking');
    const [ocrMessage,setOcrMessage] = useState('');
    const [preflightAttempt,setPreflightAttempt] = useState(0);
    const account = usePage<{ current_account?: { id: number; unit?: string } }>().props.current_account;
    const scope = account ? [account.id, account.unit, onUse ? 'pharmacy' : 'scanner'].join(':') : '';
    const [draftNotice, setDraftNotice] = useState('');
    const writing = useRef<AbortController | null>(null);
    const untouched = useRef(!initialImage);
    function forgetDraft() {
        untouched.current = false;
        writing.current?.abort();
        discardDraft(scope);
        setDraftNotice('');
    }
    useEffect(() => {
        if (!scope || !untouched.current) return;
        let cancelled = false;
        void restoreDraft<{ data: Omit<Fields, 'image'>; reason: string }>(scope).then(saved => {
            if (!saved || cancelled || !untouched.current) return;
            form.setData({ ...saved.fields.data, image: saved.image });
            setCustomReason(saved.fields.reason);
            setDraftNotice('Draf dipulihkan tanpa mengirim ulang foto. Periksa data sebelum menyimpan.');
        }).catch(() => { if (!cancelled) setDraftNotice('Pemulihan draf tidak tersedia di perangkat ini.'); });
        return () => { cancelled = true; };
    }, [scope]);
    useEffect(() => {
        const { image, ...data } = form.data;
        if (!scope || !image || (reuseMessage && window.parent !== window)) return;
        const controller = new AbortController();
        writing.current = controller;
        const timer = window.setTimeout(() => {
            if (controller.signal.aborted) return;
            void saveDraft(scope, image, { data, reason: customReason }, controller.signal)
                .catch(() => { if (!controller.signal.aborted) setDraftNotice('Draf tidak tersimpan di perangkat ini.'); });
        }, 400);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [form.data, customReason, scope, reuseMessage]);
    const lookupVersion = useRef(0);
    useEffect(() => () => { scanRequest.current?.abort(); lookupVersion.current++; }, []);
    function selectImage(image: File | null) {
        if (!image || busy || (form.processing || saving)) return;
        if (fileInput.current) fileInput.current.value = '';
        if (cameraInput.current) cameraInput.current.value = '';
        if (!['image/jpeg','image/png','image/webp'].includes(image.type) || !image.size || image.size > 8 * 1024 * 1024) {
            setError('Pilih satu foto JPG, PNG, atau WebP hingga 8 MB. Foto sebelumnya tidak diganti.');
            return;
        }
        if (!form.data.image && [form.data.citizen_id, form.data.first_name, form.data.last_name, form.data.dob, form.data.sex, form.data.nationality].some(Boolean)) {
            untouched.current = false;
            form.setData('image', image);
            setError('');
            return;
        }
        resetScan();
        form.setData({ citizen_id:'', first_name:'', last_name:'', dob:'', sex:'', nationality:'',
            change_reason:'Daftar Baru', image });
        if (ocrStatus === 'ready') void scan(image);
    }
    function manualEntry() {
        scanRequest.current?.abort();
        lookupVersion.current++;
        setBusy(false);
        setError('');
        requestAnimationFrame(() => manualInput.current?.focus());
    }
    useEffect(() => {
        if (initial.current && ocrStatus !== 'checking') {
            const image = initial.current;
            initial.current = null;
            setDraftNotice('');
            selectImage(image);
        }
    }, [ocrStatus]);

    function resetScan() {
        forgetDraft();
        setSaveError('');
        lookupVersion.current++;
        scanRequest.current?.abort();
        setBusy(false);
        form.reset(); form.clearErrors();
        setExisting(null); setError(''); setReuseMessage(''); setCustomReason(''); setReasonError('');
        if (fileInput.current) fileInput.current.value = '';
        if (cameraInput.current) cameraInput.current.value = '';
    }
    async function save(event: React.FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (busy || (form.processing || saving) || !form.data.image) return;
        if (form.data.change_reason === 'custom' && !customReason.trim()) {
            setReasonError('Alasan custom wajib diisi.');
            return;
        }
        setReasonError('');
        if (!form.data.first_name.trim() || !form.data.last_name.trim()) {
            setSaveError('Nama depan dan nama belakang wajib diisi.');
            return;
        }
        if (onUse || window.parent !== window) {
            const citizen = form.data.citizen_id.trim().toUpperCase();
            if (onUse && !/^[A-Z0-9]{6,20}$/.test(citizen)) {
                setSaveError('Citizen ID transaksi harus berupa 6–20 huruf atau angka.');
                return;
            }
            const payload = new FormData();
            payload.set('action', 'save_identity');
            for (const [key, value] of Object.entries(form.data)) {
                if (value !== null && value !== '') payload.set(key, value);
            }
            payload.set('citizen_id', citizen);
            if (form.data.change_reason === 'custom') payload.set('change_reason', customReason.trim());
            setSaveError(''); setSaving(true); onSaving?.(true);
            try {
                const response = await fetch('/dashboard/identity_test.php', {
                    method:'POST', credentials:'same-origin', body:payload,
                    headers:{Accept:'application/json', ...csrfHeaders()},
                });
                const data = await response.json().catch(() => null);
                if (!response.ok || !data?.success || !data.identity_id) {
                    const reason = Object.values(data?.errors ?? {}).flat().find(value => typeof value === 'string');
                    setSaveError(typeof reason === 'string' ? reason : 'Identitas belum tersimpan. Periksa data dan sesi Anda.');
                    return;
                }
                if (onUse) {
                    forgetDraft();
                    onUse(citizen);
                } else {
                    window.parent.postMessage({
                        identity_id: data.identity_id, citizen_id: citizen,
                        first_name: form.data.first_name.trim(), last_name: form.data.last_name.trim(),
                    }, window.location.origin);
                    resetScan();
                    setReuseMessage(data.message);
                }
            } catch {
                setSaveError('Koneksi terputus. Periksa Citizen ID sebelum mencoba kembali.');
            } finally { setSaving(false); onSaving?.(false); }
            return;
        }
        form.transform(data => ({ ...data, change_reason: data.change_reason === 'custom' ? customReason.trim() : data.change_reason }));
        form.post('/dashboard/identity-scanner', { forceFormData: true, onSuccess: resetScan });
    }
    useEffect(() => {
        const controller = new AbortController();
        async function preflight() {
            setOcrStatus('checking');
            setOcrMessage('');
            try {
                const response = await fetch('/dashboard/identity_test.php', {
                    method: 'POST', credentials: 'same-origin', signal: controller.signal,
                    headers: { Accept: 'application/json', ...csrfHeaders() },
                    body: new URLSearchParams({ action: 'ocr_preflight' }),
                });
                const data = await response.json().catch(() => null) as { ok?: boolean; message?: string } | null;
                if (!controller.signal.aborted) {
                    setOcrStatus(response.ok && data?.ok ? 'ready' : 'unavailable');
                    if (!response.ok || !data?.ok) setOcrMessage(data?.message || 'Layanan OCR belum tersedia.');
                }
            } catch {
                if (!controller.signal.aborted) {
                    setOcrStatus('unavailable');
                    setOcrMessage('Layanan OCR tidak dapat dihubungi.');
                }
            }
        }
        void preflight();
        return () => controller.abort();
    }, [preflightAttempt]);
    async function check(id:string) {
        if (!/^[a-z0-9]{6,32}$/i.test(id)) return null;
        const version = ++lookupVersion.current;
        const response = await fetch('/dashboard/identity-scanner/'+encodeURIComponent(id.toUpperCase()), {headers:{Accept:'application/json'}});
        if (!response.ok) throw new Error('Data identitas tidak dapat diperiksa.');
        const result = await response.json() as Identity | null;
        if (version === lookupVersion.current) setExisting(result);
        return version === lookupVersion.current ? result : null;
    }
    function useExisting(identity: Identity) {
        form.setData(current => ({ ...current, citizen_id: identity.citizen_id,
            first_name: identity.first_name, last_name: identity.last_name,
            dob: identity.dob ?? '', sex: identity.sex ?? '', nationality: identity.nationality ?? '' }));
        setReuseMessage('Data tersimpan digunakan. Tidak ada versi baru yang dibuat.');
        if (onUse) {
            forgetDraft();
            onUse(identity.citizen_id);
        } else if (window.parent !== window) {
            forgetDraft();
            window.parent.postMessage({ identity_id: identity.id, citizen_id: identity.citizen_id,
                first_name: identity.first_name, last_name: identity.last_name, auto_closed: true }, window.location.origin);
        }
    }
    async function scan(image: File) {
        if (busy || (form.processing || saving)) return;
        const controller = new AbortController();
        scanRequest.current = controller;
        lookupVersion.current++;
        setBusy(true); setError(''); setExisting(null); setReuseMessage('');
        const payload = new FormData();
        payload.append('identity_image',image);
        try {
            const response = await fetch('/dashboard/pharmacy-summary/identity-ocr',{method:'POST',signal:controller.signal,body:payload,credentials:'same-origin',headers:{Accept:'application/json',...csrfHeaders()}});
            if (!response.ok) throw new Error(response.status === 419 ? 'Sesi aplikasi berakhir. Muat ulang halaman lalu coba kembali.' : response.status === 503 ? 'Layanan OCR tidak tersedia.' : 'Gambar gagal dibaca. Periksa foto atau isi data secara manual.');
            const data = await response.json() as Scan;
            if (controller.signal.aborted) return;
            if (!data.citizen_id && !data.first_name && !data.last_name) throw new Error('Identitas tidak terbaca. Pindai ulang atau isi secara manual.');
            form.setData(current => ({...current,citizen_id:data.citizen_id ?? '',first_name:data.first_name ?? '',last_name:data.last_name ?? '',
                dob:data.dob ?? '',sex:data.sex ?? '',nationality:data.nationality ?? ''}));
            if (data.citizen_id) {
                const identity = await check(data.citizen_id);
                if (!controller.signal.aborted && identity && data.first_name && data.last_name && identity.first_name === data.first_name.trim()
                    && identity.last_name === data.last_name.trim()) useExisting(identity);
            }
        } catch (err) { if (!controller.signal.aborted) setError(err instanceof Error ? err.message : 'Pemindaian gagal.'); }
        finally { if (scanRequest.current === controller) setBusy(false); }
    }
    async function lookup() {
        setError('');
        try { await check(form.data.citizen_id); } catch (err) { setError(err instanceof Error ? err.message : 'Pemeriksaan gagal.'); }
    }
    return <>
        <Card onChangeCapture={() => { untouched.current = false; }}><CardContent className="space-y-4">
            {draftNotice && <p role="status" className="text-sm">{draftNotice}</p>}
            {form.data.image && <p className="text-xs text-muted-foreground">Draf terenkripsi dapat dipulihkan di tab ini selama 15 menit sejak perubahan terakhir. Reset scan untuk menghapusnya.</p>}
            <p role="status" className={ocrStatus === 'unavailable' ? 'text-destructive text-sm' : 'text-muted-foreground text-sm'}>
                {ocrStatus === 'checking' ? 'Memeriksa layanan OCR…' : ocrStatus === 'ready' ? 'Layanan OCR siap digunakan.' : `${ocrMessage} Data masih dapat diisi secara manual.`}
            </p>
            {ocrStatus === 'unavailable' && <Button type="button" variant="outline" onClick={() => setPreflightAttempt(n => n + 1)}>Periksa lagi</Button>}
            <div className={'grid gap-3 rounded-xl border border-dashed p-4 sm:grid-cols-2 ' + (dragging ? 'border-primary bg-muted' : 'border-border')}
                onDragOver={event => { event.preventDefault(); setDragging(true); }}
                onDragLeave={() => setDragging(false)}
                onDrop={event => {
                    event.preventDefault(); setDragging(false);
                    if (event.dataTransfer.files.length !== 1) { setError('Jatuhkan satu foto identitas.'); return; }
                    if (ocrStatus === 'checking') {
                        initial.current = event.dataTransfer.files[0];
                        untouched.current = false;
                        setDraftNotice('Foto akan diproses setelah pemeriksaan layanan selesai.');
                    } else selectImage(event.dataTransfer.files[0]);
                }}>
            <p className="text-muted-foreground text-sm sm:col-span-2">Tarik satu foto ke sini atau pilih dari perangkat. JPG, PNG, WebP hingga 8 MB. Foto dipindai otomatis saat OCR siap.</p>
            <label className="grid gap-2 text-sm">Foto identitas
                <Input ref={fileInput} type="file" accept="image/jpeg,image/png,image/webp" disabled={busy || (form.processing || saving) || ocrStatus === 'checking'}
                    onChange={e => selectImage(e.target.files?.[0] ?? null)} />
            </label>
            <label className="grid gap-2 text-sm">Ambil foto dengan kamera
                <Input ref={cameraInput} type="file" accept="image/*" capture="environment" disabled={busy || (form.processing || saving) || ocrStatus === 'checking'}
                    onChange={e => selectImage(e.target.files?.[0] ?? null)} />
            </label>
            </div>
            {form.data.image && <IdentityPhotoPreview image={form.data.image} />}
            <div className="flex flex-wrap gap-2">
            <Button type="button" disabled={!form.data.image || busy || (form.processing || saving) || ocrStatus !== 'ready'}
                onClick={() => form.data.image && void scan(form.data.image)}>{busy ? 'Memindai…' : form.data.image ? 'Pindai ulang' : 'Pindai identitas'}</Button>
            {form.data.image && <Button type="button" variant="secondary" disabled={(form.processing || saving)} onClick={manualEntry}>Isi manual</Button>}
            {form.data.image && <Button type="button" variant="outline" disabled={busy || (form.processing || saving)} onClick={resetScan}>Reset scan</Button>}
            </div>
            {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
        </CardContent></Card>
        <Card><CardContent><form className="space-y-4" onChangeCapture={() => { untouched.current = false; setReuseMessage(''); }} onSubmit={save}>
            <fieldset disabled={busy || (form.processing || saving)} className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <label className="grid gap-1 text-sm">Citizen ID<Input ref={manualInput} required maxLength={32} value={form.data.citizen_id}
                    onChange={e => {lookupVersion.current++;form.setData('citizen_id',e.target.value.toUpperCase());setExisting(null);setReuseMessage('');}} onBlur={lookup} /></label>
                <label className="grid gap-1 text-sm">Nama depan<Input required maxLength={100} value={form.data.first_name}
                    onChange={e => form.setData('first_name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Nama belakang<Input required maxLength={100} value={form.data.last_name}
                    onChange={e => form.setData('last_name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal lahir<Input type="date" value={form.data.dob}
                    onChange={e => form.setData('dob',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Jenis kelamin<Select value={form.data.sex} onValueChange={value => form.setData('sex',value ?? '')} disabled={busy || (form.processing || saving)}>
                    <SelectTrigger className="w-full" aria-label="Jenis kelamin"><SelectValue /></SelectTrigger>
                    <SelectContent><SelectItem value="">Pilih</SelectItem><SelectItem value="M">Pria</SelectItem><SelectItem value="F">Perempuan</SelectItem></SelectContent>
                </Select></label>
                <label className="grid gap-1 text-sm">Kewarganegaraan<Input maxLength={50} value={form.data.nationality}
                    onChange={e => form.setData('nationality',e.target.value)} /></label>
            </fieldset>
            {existing && <div className="border-border space-y-1 rounded-lg border p-3 text-sm">
                <p className="font-medium">Identitas tersimpan · {existing.first_name} {existing.last_name}</p>
                <p>{existing.dob ?? '—'} · {existing.sex ?? '—'} · {existing.nationality ?? '—'}</p>
                {form.data.first_name && (form.data.first_name !== existing.first_name || form.data.last_name !== existing.last_name)
                    && <p role="alert" className="text-destructive">Citizen ID sama, nama berbeda. Periksa data sebelum menyimpan versi baru.</p>}
                {existing.versions.map(v => <p className="text-muted-foreground" key={v.id}>Versi {v.id} · {v.created_at} · {v.reason ?? '—'}</p>)}
                <Button type="button" variant="outline" disabled={saving || busy} onClick={() => useExisting(existing)}>{onUse ? 'Gunakan data tersimpan di farmasi' : 'Gunakan data tersimpan'}</Button>
            </div>}
            {reuseMessage && <p role="status" className="text-muted-foreground text-sm">{reuseMessage}</p>}
            <label className="grid gap-1 text-sm">Alasan perubahan
                <Select value={form.data.change_reason} disabled={busy || (form.processing || saving)}
                    onValueChange={value => { if (value) form.setData('change_reason',value); setReasonError(''); }}>
                    <SelectTrigger aria-label="Alasan perubahan" className="w-full"><SelectValue /></SelectTrigger>
                    <SelectContent>
                        {['Daftar Baru','Oplas','Karena Keinginan Sendiri','Lainnya'].map(reason => <SelectItem key={reason} value={reason}>{reason}</SelectItem>)}
                        <SelectItem value="custom">Custom (Isi Manual)</SelectItem>
                    </SelectContent>
                </Select>
            </label>
            {form.data.change_reason === 'custom' && <label className="grid gap-1 text-sm">Alasan custom
                <Input required maxLength={1000} value={customReason} onChange={e => setCustomReason(e.target.value)} />
            </label>}
            {saveError && <p role="alert" className="text-destructive text-sm">{saveError}</p>}
            {reasonError && <p role="alert" className="text-destructive text-sm">{reasonError}</p>}
            {Object.values(form.errors).map((message,i) => <p role="alert" className="text-destructive text-sm" key={i}>{String(message)}</p>)}
            <Button type="submit" disabled={(form.processing || saving) || busy || !form.data.image}>{saving ? 'Menyimpan…' : onUse ? 'Simpan dan gunakan di farmasi' : 'Simpan identitas'}</Button>
        </form></CardContent></Card>
    </>;
}
