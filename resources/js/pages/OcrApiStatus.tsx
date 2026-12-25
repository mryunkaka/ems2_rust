import { ApiSettingsNav } from '@/components/api-settings-nav';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Key = {id:number; label:string; enabled:boolean; tested:string | null; status:string | null; error:string | null;
    engine1:number | null; engine2:number | null; engine3:number | null; usage_checked:string | null; last_used:string | null};
function KeyDetails({ k, ready }: { k: Key; ready: boolean }) {
    const replacement = useForm({label:k.label,api_key:''});
    const base = '/dashboard/ocr-api-status/' + k.id;
    const format = (n:number) => n.toLocaleString('id-ID');
    const verified = (k.engine1 ?? 0) + (k.engine2 ?? 0) + (k.engine3 ?? 0) > 0 || k.status === 'success';
    const combined = k.engine1 !== null && k.engine2 !== null ? k.engine1 + k.engine2 : null;
    function toggle() {
        if (confirm('Ubah status key ini?')) router.post(base+'/toggle',{enabled:k.enabled ? '0' : '1'});
    }
    return <div className="border-border space-y-2 rounded-xl border p-4">
        <div className="flex flex-wrap items-center gap-2"><h3 className="font-semibold">{k.label}</h3>
            <Badge variant={k.enabled ? 'secondary' : 'destructive'}>{k.enabled ? 'Aktif' : 'Nonaktif'}</Badge></div>
        <p className="text-muted-foreground text-sm">Engine 1 · {k.engine1 ?? '—'} | Engine 2 · {k.engine2 ?? '—'} | Engine 3 · {k.engine3 ?? '—'}</p>
        <p className="text-muted-foreground text-sm">
            {combined === null ? 'Engine 1+2: belum dicek' : verified ? `Engine 1+2: ${format(combined)} / 25.000 · sisa ~${format(Math.max(0,25000-combined))}` : 'Engine 1+2: pemakaian belum terverifikasi'}<br />
            {k.engine3 === null ? 'Engine 3: belum dicek' : verified ? `Engine 3: ${format(k.engine3)} / 1.000 · sisa ~${format(Math.max(0,1000-k.engine3))}` : 'Engine 3: pemakaian belum terverifikasi'}<br />
            Snapshot {k.usage_checked ?? 'belum pernah'}. Data provider mencakup sampai akhir hari sebelumnya. Sisa kuota merupakan perkiraan.
        </p>
        <p className="text-muted-foreground text-sm">Tes terakhir {k.tested ?? '—'} · {k.status ?? '—'} {k.error && '· '+k.error}</p>
        <p className="text-muted-foreground text-sm">Terakhir digunakan {k.last_used ?? '—'}</p>
        <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={toggle}>{k.enabled ? 'Nonaktifkan' : 'Aktifkan'}</Button>
            <Button variant="outline" disabled={!ready || !k.enabled} onClick={() => {
                if (confirm('Uji key ini? Pengujian menggunakan satu konversi OCR.')) router.post(base+'/test');
            }}>Tes gambar</Button>
            <Button variant="outline" disabled={!ready} onClick={() => router.post(base+'/usage')}>Perbarui kuota</Button>
            <Button variant="destructive" onClick={() => { if (confirm('Hapus key ini?')) router.post(base+'/delete'); }}>Hapus</Button>
        </div>
        <details><summary className="cursor-pointer text-sm font-medium">Ganti key</summary>
            <form className="mt-3 grid gap-3 md:grid-cols-[1fr_2fr_auto]" onSubmit={e => {
                e.preventDefault(); replacement.post(base+'/replace',{onSuccess:() => replacement.reset('api_key')});
            }}>
                <label className="grid gap-1 text-sm">Label<Input required maxLength={100} value={replacement.data.label}
                    onChange={e => replacement.setData('label',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">API key pengganti<Input required type="password" autoComplete="new-password"
                    maxLength={512} value={replacement.data.api_key} onChange={e => replacement.setData('api_key',e.target.value)} /></label>
                <Button type="submit" disabled={!ready || replacement.processing}>Simpan</Button>
                {Object.values(replacement.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
            </form>
        </details>
    </div>;
}
export default function OcrApiStatus({keys,ready,can_manage}:{keys:Key[];ready:boolean;can_manage:boolean}) {
    const form=useForm({label:'',api_key:''});
    const {status}=usePage<{status?:string}>().props;
    const base='/dashboard/ocr-api-status';
    return <><Head title="OCR API Status" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        {can_manage && <ApiSettingsNav />}
        <header><h1 className="text-2xl font-semibold">OCR API Status</h1>
            <p className="text-muted-foreground text-sm">Kelola API key OCR.Space dan pantau pemakaian layanan.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {!can_manage ? <Card><CardContent>Pengaturan key OCR hanya tersedia untuk Programmer Roxwood.</CardContent></Card> : <>
        {!ready && <p role="alert" className="text-destructive">Penyimpanan key belum siap. Secret enkripsi perlu dikonfigurasi.</p>}
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">API key OCR.Space</h2>
            <p className="text-muted-foreground text-sm">Key disimpan terenkripsi. Gunakan key milik organisasi Anda.</p>
            <form className="grid items-end gap-3 md:grid-cols-[1fr_2fr_auto]" onSubmit={e => {
                e.preventDefault();form.post(base,{onSuccess:() => form.reset()});}}>
                <label className="grid gap-1 text-sm">Label<Input required maxLength={100} value={form.data.label}
                    onChange={e => form.setData('label',e.target.value)} placeholder="Key utama" /></label>
                <label className="grid gap-1 text-sm">API key baru<Input required type="password" autoComplete="new-password" maxLength={512}
                    value={form.data.api_key} onChange={e => form.setData('api_key',e.target.value)} /></label>
                <Button type="submit" disabled={!ready || form.processing}>Tambah key</Button>
            </form>{Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
            <a className="text-primary text-sm underline" href="https://ocr.space/ocrapi" target="_blank" rel="noreferrer">OCR.Space API</a>
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-lg font-semibold">Pemakaian dan status key</h2>
            <Button variant="outline" disabled={!ready || !keys.some(k => k.enabled)} onClick={() => {
                if (confirm('Uji key aktif secara berurutan? Setiap percobaan menggunakan satu konversi OCR.')) router.post(base+'/test-enabled');
            }}>Uji key aktif</Button>
            </div>
            {!keys.length && <p className="text-muted-foreground">Belum ada API key tersimpan.</p>}
            {keys.map(k => <KeyDetails key={k.id} k={k} ready={ready} />)}
        </CardContent></Card></>}
    </main></AppShell></>;
}
