import { Input } from '@/components/ui/input';
import { ApiSettingsNav } from '@/components/api-settings-nav';
import { Head, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

type Control = {key:string; name:string; description:string; enabled:boolean; effective:boolean; updated_at:string | null};
function Connection({service, ready, enabled, unit}: {service: 'duty' | 'records'; ready:boolean; enabled:boolean; unit:string}) {
    const [key, setKey] = useState('');
    const [pending, setPending] = useState(false);
    const [error, setError] = useState('');
    const title = service === 'duty' ? 'Jam duty' : 'Rekam medis';
    function submit(action: 'test' | 'replace') {
        setError('');
        router.post('/dashboard/api-controls/connection', {service, action, ...(action === 'replace' && {api_key:key.trim()})}, {
            preserveScroll: true,
            onStart: () => setPending(true),
            onError: errors => setError(errors.api_key || 'Periksa kembali pengaturan API.'),
            onFinish: () => { setPending(false); setKey(''); },
        });
    }
    return <Card><CardContent className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-semibold">{title}</h2>
            <Badge variant={ready ? 'secondary' : 'outline'}>{ready ? 'Kunci tersedia' : 'Belum dikonfigurasi'}</Badge>
        </div>
        <p className="text-sm text-muted-foreground">{service === 'duty'
            ? 'Roxwood dan Alta memakai satu kunci. Setiap unit hanya melihat jam duty miliknya.'
            : 'Token khusus ' + unit + '. Uji koneksi hanya membaca halaman pertama tanpa menyimpan rekam medis.'}</p>
        <form className="space-y-3" onSubmit={e => { e.preventDefault(); submit('replace'); }}>
            <label className="grid gap-2 text-sm">Kunci baru untuk {title.toLowerCase()}
                <Input type="password" autoComplete="new-password" required minLength={8} maxLength={512}
                    disabled={!enabled || pending} placeholder="Masukkan hanya untuk mengganti kunci"
                    value={key} onChange={e => setKey(e.target.value)} />
            </label>
            <div className="flex flex-wrap gap-2">
                <Button type="submit" disabled={!enabled || pending || !key.trim()}>Uji dan simpan</Button>
                <Button variant="outline" type="button" onClick={() => submit('test')} disabled={!enabled || pending || !ready}>Uji kunci aktif</Button>
            </div>
        </form>
        {pending && <p role="status" className="text-sm">Memeriksa koneksi…</p>}
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
    </CardContent></Card>;
}

export default function ApiControls({controls,duty_ready,records_ready,unit}:{controls:Control[]; duty_ready:boolean; records_ready:boolean; unit:string}) {
    const enabled = controls.some(c => c.key === 'medical_center' && c.effective);
    const {status} = usePage<{status?:string}>().props;
    const [pending, setPending] = useState<string | null>(null);
    function toggle(c:Control) {
        if (confirm((c.enabled ? 'Nonaktifkan ' : 'Aktifkan ')+c.name+'?')) {
            router.post('/dashboard/api-controls',{key:c.key,enabled:c.enabled ? '0' : '1'}, {
                onStart: () => setPending(c.key), onFinish: () => setPending(null),
            });
        }
    }
    return <><Head title="Pengaturan API" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <ApiSettingsNav />
        <header><h1 className="text-2xl font-semibold">Pengaturan API</h1>
            <p className="text-muted-foreground text-sm">Kunci baru disimpan setelah koneksi berhasil. Kunci lama tetap berlaku jika pengujian gagal.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {!enabled && <p role="status">Aktifkan sakelar utama dan Medical Center untuk menguji koneksi.</p>}
        <div className="grid gap-3 lg:grid-cols-2">
            <Connection service="duty" ready={duty_ready} enabled={enabled} unit={unit} />
            <Connection service="records" ready={records_ready} enabled={enabled} unit={unit} />
        </div>
        <h2 className="text-lg font-semibold">Akses layanan</h2>
        <div className="grid gap-3 lg:grid-cols-2">{controls.map(c => <Card key={c.key}><CardContent className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2"><h2 className="text-lg font-semibold">{c.name}</h2>
                <Badge variant={c.effective ? 'secondary' : 'destructive'}>{c.effective ? 'Aktif' :
                    c.enabled ? 'Nonaktif — sakelar utama mati' : 'Nonaktif'}</Badge></div>
            <p className="text-muted-foreground text-sm">{c.description}</p>
            {c.updated_at && <p className="text-muted-foreground text-xs">Diubah {c.updated_at} WIB</p>}
            <Button variant="outline" disabled={pending !== null} onClick={() => toggle(c)}>{c.enabled ? 'Nonaktifkan' : 'Aktifkan'}</Button>
        </CardContent></Card>)}</div>
        <p className="text-muted-foreground text-sm">Perubahan berlaku untuk request baru pada integrasi yang menggunakan kontrol ini. Request yang sedang berjalan tidak dibatalkan.</p>
    </main></AppShell></>;
}
