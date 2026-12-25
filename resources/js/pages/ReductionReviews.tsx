import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useSearchableTable } from '@/components/table-pagination';
import { Textarea } from '@/components/ui/textarea';

type Review = { id: number; name: string; submitter: string | null; case_code: string | null; kind: string; points: number; date: string; notes: string | null;
    status: string; record: string | null; patient: string | null; reviewer: string | null; review_notes: string | null };
const activityLabels: Record<string,string> = {social_service:'Kegiatan sosial',assistant_minor:'Asisten tindakan minor',
    assistant_major:'Asisten tindakan mayor',dpjp_minor:'DPJP operasi minor',dpjp_major:'DPJP operasi mayor'};
export default function ReductionReviews({ reviews }: { reviews: Review[] }) {
    const [filter, setFilter] = useState('pending');
    const [selected, setSelected] = useState<Review | null>(null);
    const form = useForm({ status: 'approved', notes: '' });
    const { status } = usePage<{ status?: string }>().props;
    const list=useSearchableTable(reviews.filter(r=>filter==='all'||r.status===filter),{
        Medis:r=>r.name,Tanggal:r=>r.date,Kegiatan:r=>activityLabels[r.kind] ?? r.kind,Poin:r=>r.points,
    },'Cari medis, pasien, kasus, atau catatan',r=>[r.record,r.patient,r.kind,r.case_code,r.notes,r.submitter,r.reviewer,r.review_notes]);
    function decide(r: Review, decision: string) {
        form.setData({ status: decision, notes: '' }); form.clearErrors(); setSelected(r);
    }
    return <><Head title="Point Reduction Reviews" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Point Reduction Reviews</h1>
            <p className="text-muted-foreground text-sm">Validasi kegiatan medis untuk pengurangan poin Komdis.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><div className="flex flex-col gap-2 sm:flex-row">

            <FormSelect className={nativeSelectClass()} value={filter} onValueChange={selectedValue => { setFilter(selectedValue);list.reset(); }}>
                <option value="pending">Menunggu</option><option value="approved">Disetujui</option><option value="rejected">Ditolak</option><option value="all">Semua</option>
            </FormSelect></div>
            {list.controls}{list.sortControls}
            {list.rows.map(r => <div key={r.id} className="border-border space-y-2 rounded-xl border p-4">
                <p className="font-semibold">{r.name} · −{r.points} poin</p>
                {r.submitter && <p className="text-muted-foreground text-sm">Diajukan oleh: {r.submitter}</p>}
                <p className="text-muted-foreground text-sm">{activityLabels[r.kind] ?? r.kind} · {r.date} · {r.status}</p>
                {r.case_code && <p className="text-sm">Kasus terkait: {r.case_code}</p>}
                {r.record && <p className="text-sm">Rekam medis {r.record} · {r.patient ?? '—'}</p>}
                {r.notes && <p className="text-sm">{r.notes}</p>}
                {r.reviewer && <p className="text-muted-foreground text-sm">{r.reviewer} · {r.review_notes ?? '—'}</p>}
                {r.status === 'pending' && <div className="flex gap-2"><Button onClick={() => decide(r,'approved')}>Setujui</Button>
                    <Button variant="outline" onClick={() => decide(r,'rejected')}>Tolak</Button></div>}
            </div>)}{!list.total && <p className="text-muted-foreground">Tidak ada pengajuan.</p>}
        </CardContent></Card>
        <Dialog open={!!selected} onOpenChange={v => { if (!v) setSelected(null); }}><DialogContent>
            <DialogHeader><DialogTitle>{form.data.status === 'approved' ? 'Setujui Pengurangan' : 'Tolak Pengurangan'}</DialogTitle>
                <DialogDescription>{selected && [selected.name, activityLabels[selected.kind] ?? selected.kind, selected.date, '−'+selected.points+' poin'].join(' · ')}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (selected) form.post('/dashboard/reduction-reviews/' + selected.id + '/decision', { onSuccess: () => setSelected(null) }); }}>
                <label className="grid gap-1 text-sm">Catatan validasi (opsional)<Textarea rows={2} maxLength={2000} value={form.data.notes} onChange={e => form.setData('notes',e.target.value)} /></label>
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing}>Simpan Keputusan</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
