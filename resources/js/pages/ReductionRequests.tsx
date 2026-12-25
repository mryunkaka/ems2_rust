import { useState } from 'react';
import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Option = { kind: string; label: string; points: number };
type Case = { id: number; code: string; name: string };
type Request = { id: number; kind: string; points: number; date: string; notes: string | null; status: string; review_notes: string | null; reviewer: string | null; case_code: string | null };

export default function ReductionRequests({ points, options, cases, requests }: { points: number; options: Option[]; cases: Case[]; requests: Request[] }) {
    const today = new Intl.DateTimeFormat('en-CA', { timeZone: 'Asia/Jakarta', year: 'numeric', month: '2-digit', day: '2-digit' }).format(new Date());
    const form = useForm({ kind: '', date: today, case_id: '' as string, notes: '' });
    const [query,setQuery]=useState('');
    const labels:Record<string,string>={pending:'Menunggu Validasi',approved:'Disetujui',rejected:'Ditolak'};
    const history=useSearchableTable(requests,{
        Tanggal:r=>r.date,Kegiatan:r=>options.find(o=>o.kind===r.kind)?.label ?? r.kind,Poin:r=>r.points,Status:r=>labels[r.status],
    },'Cari kegiatan, kasus, status, atau catatan',r=>[r.case_code,r.notes,r.review_notes,r.reviewer],{key:'Tanggal',descending:true});
    const { status } = usePage<{ status?: string }>().props;
    return <><Head title="Point Reduction Requests" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Point Reduction Requests</h1>
            <p className="text-muted-foreground text-sm">Ajukan kegiatan pengurangan poin untuk divalidasi COMDIS.</p></div>
            <Card><CardContent><p className="text-muted-foreground text-sm">Poin Aktif</p><p className="text-destructive text-2xl font-bold">{points}</p></CardContent></Card></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {points > 0 ? <Card><CardContent><h2 className="mb-4 text-lg font-semibold">Form Pengajuan Kegiatan</h2>
            <form className="grid gap-4" onSubmit={e => { e.preventDefault(); form.transform(d => ({ ...d, case_id: d.case_id ? Number(d.case_id) : null })); form.post('/dashboard/reduction-requests', { onSuccess: () => {setQuery('');form.reset('kind', 'case_id', 'notes');} }); }}>
                <label className="grid gap-1 text-sm">Jenis Kegiatan<FormSelect required className={nativeSelectClass()} value={form.data.kind} onValueChange={selectedValue => form.setData('kind',selectedValue)}>
                    <option value="">Pilih kegiatan</option>{options.map(o => <option key={o.kind} value={o.kind}>{o.label} | −{o.points} poin</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Tanggal Kegiatan<Input type="date" required value={form.data.date} onChange={e => form.setData('date',e.target.value)} /></label>
                {cases.length>0 && <Input type="search" placeholder="Cari kode atau nama kasus" aria-label="Cari kasus" value={query} onChange={e=>setQuery(e.target.value)} />}
                <label className="grid gap-1 text-sm">Kasus Terkait<FormSelect className={nativeSelectClass()} value={form.data.case_id} onValueChange={selectedValue => form.setData('case_id',selectedValue)}>
                    <option value="">Tidak terkait kasus tertentu</option>{cases.filter(c=>String(c.id)===form.data.case_id || [c.code,c.name].join(' ').toLowerCase().includes(query.trim().toLowerCase())).map(c => <option key={c.id} value={c.id}>{c.code} | {c.name}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Bukti / Catatan Kegiatan<Textarea required rows={5} maxLength={4000} value={form.data.notes} onChange={e => form.setData('notes',e.target.value)} placeholder="Jelaskan kegiatan dan bukti pelaksanaan." /></label>
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <Button type="submit" className="justify-self-start" disabled={form.processing || !form.data.kind || !form.data.notes.trim()}>Kirim Pengajuan</Button>
            </form></CardContent></Card> : <Card><CardContent>Pengajuan tersedia ketika Anda memiliki poin pelanggaran aktif.</CardContent></Card>}
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">Riwayat Pengajuan Saya</h2>
            {history.controls}{history.sortControls}
            {history.rows.map(r => <div key={r.id} className="border-border rounded-xl border p-3"><p className="font-medium">{options.find(o => o.kind === r.kind)?.label ?? r.kind} · −{r.points} poin</p>
                <p className="text-muted-foreground text-sm">{r.date} · {labels[r.status]} {r.case_code && '· '+r.case_code}</p>
                {r.notes && <p className="text-sm">{r.notes}</p>}{r.reviewer && <p className="whitespace-pre-line text-sm">{r.reviewer} · {r.review_notes || 'Tanpa catatan'}</p>}</div>)}
            {!history.total && <p className="text-muted-foreground">Tidak ada pengajuan yang sesuai.</p>}</CardContent></Card>
    </main></AppShell></>;
}
