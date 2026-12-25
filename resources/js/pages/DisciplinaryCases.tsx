import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AttachmentPreview } from '@/components/attachment-preview';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Choice = { id: number; name: string; points: number | null; tolerance: string | null };
type Item = { name: string; points: number; tolerance: string; notes: string | null };
type Case = { id: number; code: string; subject: string; subject_id: number; name: string; date: string; summary: string | null;
    points: number; status: string; action: string; letter_status: string; items: Item[];
    attachments: { id: number; name: string; available: boolean }[] };
type Form = { subject_id: number; name: string; date: string; summary: string; indications: number[]; item_notes: string[]; attachments: File[] };
const empty: Form = { subject_id: 0, name: '', date: '', summary: '', indications: [], item_notes: [], attachments: [] };

type Reduction = { id: number; subject: string; kind: string; points: number; date: string; notes: string | null; case_code: string | null };
type RecommendationLevel = [number, string, string];
const reductionLabels: Record<string,string> = { social_service: 'Kegiatan sosial', assistant_minor: 'Asisten minor', assistant_major: 'Asisten mayor', dpjp_minor: 'DPJP minor', dpjp_major: 'DPJP mayor' };
type PointEvent = { recorded: string; member: number; name: string; date: string; label: string; code: string | null; delta: number; notes: string | null };
type Balance = { name: string; added: number; reduced: number; events: (PointEvent & { before: number; after: number })[] };

function pointBalances(subjects: Choice[], ledger: PointEvent[]) {
    const balances = new Map<number, Balance>();
    for (const member of subjects) balances.set(member.id, { name: member.name, added: 0, reduced: 0, events: [] });
    for (const event of ledger) {
        const row: Balance = balances.get(event.member) ?? { name: event.name, added: 0, reduced: 0, events: [] };
        const before = Math.max(0, row.added - row.reduced);
        row.added += Math.max(0, event.delta);
        row.reduced += Math.max(0, -event.delta);
        row.events.push({ ...event, before, after: Math.max(0, row.added - row.reduced) });
        balances.set(event.member, row);
    }
    return Array.from(balances, ([id, row]) => ({ ...row, id, active: Math.max(0, row.added - row.reduced) }))
        .sort((a,b) => b.active - a.active || b.events.length - a.events.length || a.name.localeCompare(b.name));
}

function PointHistory({ balances }: { balances: ReturnType<typeof pointBalances> }) {
    const [query, setQuery] = useState('');
    const [all, setAll] = useState(false);
    const [page, setPage] = useState(0);
    const search = query.trim().toLowerCase();
    const filtered = balances.filter(row => (all || search || row.events.length) && row.name.toLowerCase().includes(search));
    const current = Math.min(page, Math.max(0, Math.ceil(filtered.length / 10) - 1));
    return <Card><CardContent className="space-y-4">
        <div><h2 className="text-lg font-semibold">Sisa poin dan riwayat</h2>
            <p className="text-sm text-muted-foreground">Pilih nama untuk melihat poin kasus, koreksi nilai, dan pengurangan sesuai urutan pencatatan. Sisa poin dihitung dari seluruh riwayat tersebut.</p></div>
        <div className="flex flex-wrap items-center gap-3">
            <Input className="max-w-md" type="search" placeholder="Cari nama petugas…" aria-label="Cari nama petugas" value={query} onChange={e=>{setQuery(e.target.value);setPage(0)}} />
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={all} onChange={e=>{setAll(e.target.checked);setPage(0)}}/>Termasuk yang belum punya riwayat</label>
        </div>
        <div className="divide-y rounded-xl border">
            {filtered.slice(current*10,current*10+10).map(row=><details key={row.id}>
                <summary className="cursor-pointer px-4 py-3 hover:bg-muted/50">
                    <span className="font-semibold">{row.name}</span>
                    <span className="ml-2 inline-block rounded-full bg-primary/10 px-2.5 py-1 text-sm font-semibold text-primary">{row.active} poin aktif</span>
                    <span className="mt-1 block text-sm text-muted-foreground sm:ml-4">Poin kasus +{row.added} · Pengurangan −{row.reduced} · {row.events.length} perubahan</span>
                </summary>
                <div className="overflow-x-auto"><table className="w-full text-left text-sm tabular-nums">
                    <thead className="bg-muted"><tr>{['Dicatat','Kasus atau kegiatan','Sebelum','Perubahan','Sisa'].map(t=><th key={t} className="whitespace-nowrap px-4 py-2">{t}</th>)}</tr></thead>
                    <tbody><tr className="border-b"><td colSpan={4} className="px-4 py-2 text-muted-foreground">Saldo awal</td><td className="px-4">0</td></tr>
                    {row.events.map((e,i)=><tr key={i} className="border-b">
                        <td className="whitespace-nowrap px-4 py-2">{e.recorded.split('-').reverse().join('/')}{e.date!==e.recorded && <span className="block text-xs text-muted-foreground">{e.delta>0?'Kasus':'Kegiatan'} {e.date.split('-').reverse().join('/')}</span>}</td>
                        <td className="min-w-48 px-4 py-2">{e.delta<0 ? reductionLabels[e.label] ?? e.label : e.label}{e.code && <span className="block text-xs text-muted-foreground">{e.code}</span>}{e.notes && <span className="mt-1 block whitespace-pre-wrap text-xs text-muted-foreground">Catatan: {e.notes}</span>}</td>
                        <td className="px-4">{e.before}</td><td className={e.delta>0?'px-4 text-destructive':'px-4 text-emerald-700 dark:text-emerald-400'}>{e.delta>0?'+':''}{e.delta}</td><td className="px-4 font-semibold">{e.after}</td>
                    </tr>)}</tbody>
                </table></div>
            </details>)}
            {!filtered.length && <p className="p-4 text-sm text-muted-foreground">Tidak ada petugas yang sesuai.</p>}
        </div>
        <div className="flex flex-wrap items-center gap-2 text-sm"><span className="mr-auto">{filtered.length} petugas · Halaman {current+1} dari {Math.max(1,Math.ceil(filtered.length/10))}</span>
            <Button variant="outline" size="sm" disabled={!current} onClick={()=>setPage(current-1)}>Sebelumnya</Button>
            <Button variant="outline" size="sm" disabled={(current+1)*10>=filtered.length} onClick={()=>setPage(current+1)}>Berikutnya</Button>
        </div>
    </CardContent></Card>;
}

export default function DisciplinaryCases({ ledger, subjects, indications, cases, reductions, recommendation_levels }: { ledger: PointEvent[]; subjects: Choice[]; indications: Choice[]; cases: Case[]; reductions: Reduction[]; recommendation_levels: RecommendationLevel[] }) {
    const balances = pointBalances(subjects, ledger ?? []);
    const caseView = useSearchableTable(cases,{
        Medis:c=>c.subject,Kasus:c=>c.name,Tanggal:c=>c.date,Poin:c=>c.points,
    },'Cari medis, kasus, pasal, atau catatan',c=>[c.code,c.status,c.summary,c.action,...c.items.flatMap(i=>[i.name,i.notes])],{key:'Tanggal',descending:true});
    const reductionView=useSearchableTable(reductions,{
        Medis:r=>r.subject,Tanggal:r=>r.date,Kegiatan:r=>reductionLabels[r.kind],Poin:r=>r.points,
    },'Cari pengurangan, kegiatan, atau kode kasus',r=>[r.case_code,r.notes],{key:'Tanggal',descending:true});
    const [reductionOpen, setReductionOpen] = useState(false);
    const [removeReduction, setRemoveReduction] = useState<Reduction | null>(null);
    const reduction = useForm({ subject_id: 0, kind: 'social_service', date: '', case_id: null as number | null, notes: '' });
    const [open, setOpen] = useState(false);
    const [indicationSearch, setIndicationSearch] = useState('');
    const [subjectSearch, setSubjectSearch] = useState('');
    const [deleting, setDeleting] = useState<Case | null>(null);
    const [adjustingPoints, setAdjustingPoints] = useState<Case | null>(null);
    const [clearingPoints, setClearingPoints] = useState(false);
    const pointAdjustment = useForm({ points: 0, notes: '' });
    const form = useForm<Form>(empty);
    const remove = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    const [reviewing, setReviewing] = useState<Case | null>(null);
    const [changingStatus, setChangingStatus] = useState<Case | null>(null);
    const decision = useForm({ indication_id: null as number | null, manual_points: 1, manual_tolerance: 'tolerable', decision_notes: '' });
    const caseStatus = useForm({ status: 'open' });
    const selectedItems=form.data.indications.map(id=>indications.find(i=>i.id===id));
    const nonTolerable=selectedItems.filter(item=>item?.tolerance==='non_tolerable').length;
    const selectedSubject = subjects.find(s => s.id === form.data.subject_id);
    const selectedPoints = indications.filter(i => form.data.indications.includes(i.id)).reduce((sum, i) => sum + (i.points ?? 0), 0);
    const selectedRecommendation = recommendation_levels.find(([minimum]) => selectedPoints >= minimum)?.[2] ?? 'Pembinaan';
    function toggle(id: number) {
        form.setData(data=>{
            const index=data.indications.indexOf(id);
            if (index<0) return {...data,indications:[...data.indications,id],item_notes:[...data.item_notes,'']};
            return {...data,indications:data.indications.filter((_,n)=>n!==index),item_notes:data.item_notes.filter((_,n)=>n!==index)};
        });
    }
    function start() {
        form.setData({...empty,date:new Date(Date.now()+7*3600000).toISOString().slice(0,10)}); form.clearErrors(); setSubjectSearch(''); setIndicationSearch(''); setOpen(true);
    }
    return <><Head title="Disciplinary Cases" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-semibold">Disciplinary Cases</h1>
            <p className="text-muted-foreground text-sm">Kelola kasus, indikasi, koreksi nilai, dan riwayat poin Komdis.</p></div><div className="flex flex-wrap gap-2"><Button variant="outline" onClick={() => { reduction.reset(); reduction.setData('date',new Date(Date.now()+7*3600000).toISOString().slice(0,10)); reduction.clearErrors(); setReductionOpen(true); }}>Tambah Pengurangan</Button><Button onClick={start}>Tambah Kasus</Button></div></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{[
            ['Medis Terdata',new Set(cases.map(c => c.subject)).size],['Total Kasus',cases.length],
            ['Total Poin Aktif',balances.reduce((n,c) => n+c.active,0)],['Surat Menunggu',cases.filter(c => c.letter_status === 'pending').length],
        ].map(([label,value]) => <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
        <PointHistory balances={balances} />
        <Card><CardContent className="space-y-3">{caseView.controls}
            {caseView.sortControls}
            {caseView.rows.map(c => <details key={c.id} className="border-border rounded-xl border p-4"><summary className="cursor-pointer font-semibold">{c.subject} · {c.points} poin</summary>
                <div className="mt-3 space-y-2 text-sm"><p>{c.name} · {c.date} · {c.code}</p><p className="text-muted-foreground">{c.status} · {c.action} · Surat {c.letter_status}</p>
                    {c.summary && <p className="whitespace-pre-line">{c.summary}</p>}
                    <ul className="list-disc pl-5">{c.items.map((i,n) => <li key={n}>{i.name} · {i.points} poin · {i.tolerance === 'non_tolerable' ? 'Tidak Ditoleransi' : 'Masih Ditoleransi'}{i.notes && <p className="whitespace-pre-wrap break-words">{i.notes}</p>}</li>)}</ul>
                    {c.attachments.map(a => a.available ? <AttachmentPreview key={a.id} name={a.name} url={'/dashboard/disciplinary-preview/managed-case/' + a.id} />
                        : <p className="text-muted-foreground" key={a.id}>{a.name} · Berkas lama belum tersedia</p>)}
                    {c.status === 'open' && c.points === 0 && c.items.length === 0 && <Button onClick={() => {
                        decision.reset(); decision.clearErrors(); setReviewing(c);
                    }}>Tinjau &amp; Tetapkan</Button>}
                    <Button variant="outline" onClick={() => { pointAdjustment.setData({ points: c.points, notes: '' }); pointAdjustment.clearErrors(); setClearingPoints(false); setAdjustingPoints(c); }}>Ubah Nilai</Button>
                    <Button variant="destructive" disabled={c.points === 0} onClick={() => { pointAdjustment.setData({ points: 0, notes: '' }); pointAdjustment.clearErrors(); setClearingPoints(true); setAdjustingPoints(c); }}>Hapus Nilai</Button>
                    <Button variant="outline" onClick={() => { caseStatus.setData('status', c.status); caseStatus.clearErrors(); setChangingStatus(c); }}>Ubah Status</Button>
                    <Button variant="outline" onClick={() => setDeleting(c)}>Hapus Kasus</Button></div>
            </details>)}{!caseView.total && <p className="text-muted-foreground">Belum ada kasus.</p>}
        </CardContent></Card>
        <Dialog open={!!adjustingPoints} onOpenChange={v => { if (!v) setAdjustingPoints(null); }}><DialogContent><DialogHeader>
            <DialogTitle>{clearingPoints ? 'Hapus nilai poin?' : 'Ubah nilai poin'}</DialogTitle>
            <DialogDescription>{adjustingPoints?.code} · {adjustingPoints?.subject} · nilai saat ini {adjustingPoints?.points} poin. Perubahan tersimpan di riwayat dan tidak menghapus kasus.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (adjustingPoints) pointAdjustment.post('/dashboard/disciplinary-cases/' + adjustingPoints.id + '/points', { onSuccess: () => setAdjustingPoints(null) }); }}>
                {!clearingPoints && <label className="grid gap-1 text-sm">Nilai poin baru<Input required type="number" min={0} max={1000} value={pointAdjustment.data.points} onChange={e => pointAdjustment.setData('points', Number(e.target.value))} /></label>}
                {clearingPoints && <p className="rounded-lg bg-muted p-3 text-sm">Nilai aktif kasus menjadi 0 poin. Kasus dan catatan sebelumnya tetap tersimpan.</p>}
                <label className="grid gap-1 text-sm">Catatan perubahan<Textarea required maxLength={2000} value={pointAdjustment.data.notes} onChange={e => pointAdjustment.setData('notes', e.target.value)} placeholder="Jelaskan alasan perubahan nilai" /></label>
                {Object.values(pointAdjustment.errors).map((error,i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <DialogFooter><Button type="submit" variant={clearingPoints ? 'destructive' : 'default'} disabled={pointAdjustment.processing || !pointAdjustment.data.notes.trim()}>{clearingPoints ? 'Hapus nilai' : 'Simpan nilai'}</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Riwayat Pengurangan Poin</h2>
            {reductionView.controls}{reductionView.sortControls}
            {reductionView.rows.map(r => <div key={r.id} className="border-border flex flex-wrap items-center justify-between gap-2 rounded-xl border p-3">
                <div><p className="font-medium">{r.subject} · −{r.points} poin</p><p className="text-muted-foreground text-sm">{reductionLabels[r.kind] ?? r.kind} · {r.date} · {r.case_code ?? '—'}</p>
                    {r.notes && <p className="text-sm">{r.notes}</p>}</div><Button variant="ghost" onClick={() => setRemoveReduction(r)}>Hapus</Button></div>)}
            {!reductionView.total && <p className="text-muted-foreground text-sm">Belum ada pengurangan.</p>}
        </CardContent></Card>
        <Dialog open={reductionOpen} onOpenChange={setReductionOpen}><DialogContent><DialogHeader><DialogTitle>Tambah Pengurangan Poin</DialogTitle>
            <DialogDescription>Nilai poin mengikuti pengaturan kegiatan medis.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); reduction.post('/dashboard/disciplinary-reductions', { onSuccess: () => setReductionOpen(false) }); }}>
                <label className="grid gap-1 text-sm">Medis<FormSelect required className={nativeSelectClass()} value={reduction.data.subject_id || ''}
                    onValueChange={selectedValue => { reduction.setData('subject_id',Number(selectedValue)); reduction.setData('case_id',null); }}><option value="">Pilih medis</option>
                    {subjects.map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Jenis Kegiatan<FormSelect className={nativeSelectClass()} value={reduction.data.kind}
                    onValueChange={selectedValue => reduction.setData('kind',selectedValue)}>{Object.entries(reductionLabels).map(([k,v]) => <option key={k} value={k}>{v}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Tanggal<Input required type="date" value={reduction.data.date} onChange={e => reduction.setData('date',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Kasus Terkait<FormSelect className={nativeSelectClass()} value={reduction.data.case_id ?? ''}
                    onValueChange={selectedValue => reduction.setData('case_id',selectedValue ? Number(selectedValue) : null)}><option value="">Tanpa kasus terkait</option>
                    {cases.filter(c => c.subject_id === reduction.data.subject_id).map(c => <option key={c.id} value={c.id}>{c.code} · {c.name}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={5000} value={reduction.data.notes} onChange={e => reduction.setData('notes',e.target.value)} /></label>
                {Object.values(reduction.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" disabled={reduction.processing}>Simpan Pengurangan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!removeReduction} onOpenChange={v => { if (!v) setRemoveReduction(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus pengurangan?</DialogTitle>
            <DialogDescription>{removeReduction?.subject} · {removeReduction?.points} poin</DialogDescription></DialogHeader>
            <Button variant="destructive" disabled={remove.processing} onClick={() => { if (removeReduction) remove.post('/dashboard/disciplinary-reductions/' + removeReduction.id + '/delete', { onSuccess: () => setRemoveReduction(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl"><DialogHeader>
            <DialogTitle>Tambah Kasus Komdis</DialogTitle><DialogDescription>Pilih medis dan indikasi pelanggaran.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post('/dashboard/disciplinary-cases', { forceFormData: true, onSuccess: () => setOpen(false) }); }}>
                <label className="grid gap-1 text-sm">Cari Medis<Input value={subjectSearch} placeholder={selectedSubject?.name ?? 'Ketik nama medis'} onChange={e => setSubjectSearch(e.target.value)} /></label>
                <FormSelect required className={nativeSelectClass()} value={form.data.subject_id || ''} onValueChange={selectedValue => form.setData('subject_id',Number(selectedValue))}>
                    <option value="">Pilih medis</option>{subjects.filter(s => s.name.toLowerCase().includes(subjectSearch.toLowerCase()) || s.id === form.data.subject_id).map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</FormSelect>
                <label className="grid gap-1 text-sm">Nama Kasus<Input required maxLength={150} value={form.data.name} onChange={e => form.setData('name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal Kasus<Input required type="date" value={form.data.date} onChange={e => form.setData('date',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Ringkasan<Textarea maxLength={10000} value={form.data.summary} onChange={e => form.setData('summary',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Indikasi Pelanggaran<Input value={indicationSearch} onChange={e => setIndicationSearch(e.target.value)} placeholder="Cari pasal" /></label>
                <div className="border-border max-h-48 space-y-2 overflow-y-auto rounded-lg border p-3">{indications.filter(i => i.name.toLowerCase().includes(indicationSearch.toLowerCase())).map(i =>
                    <label key={i.id} className="flex items-center gap-2 text-sm"><Checkbox  disabled={selectedItems.length>=30 && !form.data.indications.includes(i.id)} checked={form.data.indications.includes(i.id)} onCheckedChange={() => toggle(i.id)} />{i.name} · {i.points} poin</label>)}</div>
                {selectedItems.map((item,index)=>item && <fieldset key={item.id} className="space-y-2 rounded-lg border p-3">
                    <legend className="px-1 text-sm font-medium">{item.name} · {item.points} poin</legend>
                    <p className="text-muted-foreground text-xs">{item.tolerance==='non_tolerable'?'Tidak ditoleransi':'Masih ditoleransi'}</p>
                    <label className="grid gap-1 text-sm">Catatan indikasi
                        <Textarea rows={2} maxLength={5000} value={form.data.item_notes[index]} onChange={e=>{
                            const text=e.target.value;
                            form.setData('item_notes',form.data.item_notes.map((value,n)=>n===index?text:value));
                        }} />
                    </label>
                    <Button type="button" variant="outline" size="sm" onClick={()=>toggle(item.id)}>Hapus indikasi</Button>
                </fieldset>)}
                <div className="bg-muted rounded-lg p-3 text-sm" aria-live="polite">
                    <p>{selectedItems.length} dari 30 indikasi dipilih · {nonTolerable} tidak ditoleransi</p>
                    <p>Total poin kasus <strong>{selectedPoints}</strong></p>
                    <p>Rekomendasi kasus <strong>{selectedRecommendation}</strong></p></div>
                <label className="grid gap-1 text-sm">Lampiran<Input type="file" multiple accept=".pdf,.jpg,.jpeg,.png,.webp" onChange={e => {
                    const files=Array.from(e.target.files ?? []);
                    if(files.length>10 || files.some(f=>!f.size || f.size>8*1024*1024)){
                        e.target.value='';
                        form.setData('attachments',[]);
                        form.setError('attachments','Pilih maksimal 10 lampiran berukuran hingga 8 MB per berkas.');
                    } else {
                        form.clearErrors('attachments');
                        form.setData('attachments',files);
                    }
                }} /></label>
                {form.data.attachments.map((file,i)=><p key={i} className="text-muted-foreground break-all text-xs">{file.name} · {(file.size/1024).toFixed(1)} KB</p>)}
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing || !form.data.indications.length}>Simpan Kasus</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!reviewing} onOpenChange={v => { if (!v) setReviewing(null); }}><DialogContent><DialogHeader>
            <DialogTitle>Tinjau &amp; Tetapkan</DialogTitle><DialogDescription>{reviewing?.code} · {reviewing?.subject}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (reviewing) decision.post('/dashboard/disciplinary-cases/' + reviewing.id + '/decision', { onSuccess: () => setReviewing(null) }); }}>
                <label className="grid gap-1 text-sm">Pasal atau indikasi<FormSelect className={nativeSelectClass()} value={decision.data.indication_id ?? ''}
                    onValueChange={selectedValue => decision.setData('indication_id', selectedValue ? Number(selectedValue) : null)}>
                    <option value="">Tetapkan manual</option>{indications.map(i => <option key={i.id} value={i.id}>{i.name} · {i.points} poin</option>)}</FormSelect></label>
                {decision.data.indication_id === null && <><label className="grid gap-1 text-sm">Poin manual<Input type="number" min={1} max={1000} required value={decision.data.manual_points}
                    onChange={e => decision.setData('manual_points', Number(e.target.value))} /></label>
                    <label className="grid gap-1 text-sm">Tingkat toleransi<FormSelect className={nativeSelectClass()} value={decision.data.manual_tolerance}
                        onValueChange={selectedValue => decision.setData('manual_tolerance', selectedValue)}><option value="tolerable">Dapat ditoleransi</option><option value="non_tolerable">Tidak dapat ditoleransi</option></FormSelect></label></>}
                <label className="grid gap-1 text-sm">Catatan keputusan<Textarea maxLength={5000} value={decision.data.decision_notes} onChange={e => decision.setData('decision_notes', e.target.value)} /></label>
                {Object.values(decision.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{e}</p>)}
                <DialogFooter><Button type="submit" disabled={decision.processing}>Simpan Penetapan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!changingStatus} onOpenChange={v => { if (!v) setChangingStatus(null); }}><DialogContent><DialogHeader>
            <DialogTitle>Ubah Status Kasus</DialogTitle><DialogDescription>{changingStatus?.code}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (changingStatus) caseStatus.post('/dashboard/disciplinary-cases/' + changingStatus.id + '/status', { onSuccess: () => setChangingStatus(null) }); }}>
                <FormSelect className={nativeSelectClass()} value={caseStatus.data.status} onValueChange={selectedValue => caseStatus.setData('status',selectedValue)}>
                    {['open','reviewed','escalated','closed'].map(s => <option key={s} value={s}>{s}</option>)}</FormSelect>
                <DialogFooter><Button type="submit" disabled={caseStatus.processing}>Simpan Status</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={v => { if (!v) setDeleting(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus kasus?</DialogTitle>
            <DialogDescription>{deleting?.name}. Surat dan lampiran terkait juga akan dihapus.</DialogDescription></DialogHeader>
            <Button variant="destructive" disabled={remove.processing} onClick={() => { if (deleting) remove.post('/dashboard/disciplinary-cases/' + deleting.id + '/delete', { onSuccess: () => setDeleting(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
