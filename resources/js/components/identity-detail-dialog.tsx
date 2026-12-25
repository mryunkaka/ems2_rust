import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type IdentityCard = {
    id: number; citizen_id: string; first_name: string; last_name: string; dob: string | null;
    sex: string | null; nationality: string | null; has_image: boolean; legacy_image_unavailable: boolean;
    reason: string | null; created_at: string;
};
type Detail = { active: IdentityCard; history: IdentityCard[] };

export function IdentityDetailDialog({ id, unit, close }: { id: number; unit: string; close: () => void }) {
    const [detail, setDetail] = useState<Detail | null>(null);
    const [error, setError] = useState(false);
    useEffect(() => {
        const controller = new AbortController();
        const query = new URLSearchParams({ id: String(id), unit });
        fetch('/dashboard/identity-details?'+query, {signal:controller.signal, credentials:'same-origin', headers:{Accept:'application/json'}})
            .then(response => { if (!response.ok) throw new Error('Identity unavailable'); return response.json(); })
            .then(data => { if (!controller.signal.aborted) setDetail(data); })
            .catch(() => { if (!controller.signal.aborted) setError(true); });
        return () => controller.abort();
    }, [id, unit]);
    function card(item: IdentityCard, active: boolean) {
        const query = new URLSearchParams({unit, ...(!active ? {version:String(item.id)} : {})});
        const image = '/dashboard/identity-details/'+id+'/image?'+query;
        const fields = [
            ['Nama', (item.first_name+' '+item.last_name).trim()], ['Citizen ID', item.citizen_id],
            ['Tanggal lahir', item.dob], ['Jenis kelamin', item.sex === 'M' ? 'Pria' : item.sex === 'F' ? 'Perempuan' : null],
            ['Negara', item.nationality], ...(!active ? [['Alasan', item.reason], ['Waktu', item.created_at]] : []),
        ];
        return <Card key={(active ? 'active' : 'version')+item.id}><CardContent className="space-y-3">
            <p className="font-medium">{active ? 'Data Aktif' : 'Riwayat'}</p>
            {item.has_image && <a href={image} target="_blank" rel="noreferrer"><img src={image} alt="Kartu identitas" className="max-h-48 w-full rounded-lg object-contain" /></a>}
            {!item.has_image && <p className="text-muted-foreground text-sm">{item.legacy_image_unavailable
                ? 'Foto lama belum tersedia di penyimpanan lokal.' : 'Tidak ada foto.'}</p>}
            <dl className="grid gap-2 text-sm">{fields.map(([label, value]) => <div key={label} className="grid grid-cols-[7rem_1fr] gap-2">
                <dt className="text-muted-foreground">{label}</dt><dd className="break-words">{value || '—'}</dd>
            </div>)}</dl>
        </CardContent></Card>;
    }
    return <Dialog open onOpenChange={open => { if (!open) close(); }}>
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-3xl">
            <DialogHeader><DialogTitle>Detail Identitas Konsumen</DialogTitle><DialogDescription>Data aktif dan riwayat perubahan identitas.</DialogDescription></DialogHeader>
            {error ? <p role="alert" className="text-destructive">Data identitas tidak dapat dimuat.</p> : !detail ? <p>Memuat data…</p> :
                <div className="space-y-4">{card(detail.active, true)}
                    {detail.history.length > 0 && <><h3 className="font-semibold">Riwayat Perubahan ({detail.history.length})</h3>
                        <div className="grid gap-3 md:grid-cols-2">{detail.history.map(item => card(item, false))}</div></>}
                </div>}
            <Button variant="outline" onClick={close}>Tutup</Button>
        </DialogContent>
    </Dialog>;
}
