import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AttachmentPreview } from '@/components/attachment-preview';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type CaseChoice = { id: number; label: string };
type Letter = { id: number; code: string; case_id: number; name: string; kind: string; issued: string; effective: string | null;
    title: string; notes: string | null; attachments: { id: number; name: string; available: boolean }[] };
type Form = { case_id: number; kind: string; issued: string; effective: string | null; title: string; notes: string; attachments: File[] };
const kinds: Record<string,string> = { verbal_warning: 'Peringatan Verbal', written_warning_1: 'SP 1', written_warning_2: 'SP 2',
    final_warning: 'Peringatan Terakhir', termination_review: 'Evaluasi Pemutusan' };
const empty: Form = { case_id: 0, kind: 'written_warning_1', issued: '', effective: null, title: '', notes: '', attachments: [] };

export default function WarningLetters({ cases, letters }: { cases: CaseChoice[]; letters: Letter[] }) {
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<Letter | null>(null);
    const [deleting, setDeleting] = useState<Letter | null>(null);
    const view=useSearchableTable(letters,{
        Medis:l=>l.name,Tanggal:l=>l.issued,Jenis:l=>kinds[l.kind],Judul:l=>l.title,
    },'Cari nama, jenis, catatan, atau kode surat',l=>[l.code,l.effective,l.notes],{key:'Tanggal',descending:true});
    const [caseQuery,setCaseQuery]=useState('');
    const form = useForm<Form>(empty);
    const remove = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    function edit(letter?: Letter) {
        setCaseQuery(''); setEditing(letter ?? null); form.clearErrors();
        form.setData(letter ? { case_id: letter.case_id, kind: letter.kind, issued: letter.issued, effective: letter.effective,
            title: letter.title, notes: letter.notes ?? '', attachments: [] } : {...empty,issued:new Date(Date.now()+7*3600000).toISOString().slice(0,10)});
        setOpen(true);
    }
    return <><Head title="Warning Letters" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-semibold">Warning Letters</h1>
            <p className="text-muted-foreground text-sm">Buat dan kelola surat peringatan berdasarkan kasus Komdis.</p></div>
            <Button onClick={() => edit()}>Tambah Surat</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4">{view.controls}{view.sortControls}
            {view.rows.map(l => <div key={l.id} className="border-border space-y-2 rounded-xl border p-4">
                <p className="font-semibold">{l.title}</p><p className="text-sm">{l.name} · {kinds[l.kind] ?? l.kind}</p>
                <p className="text-muted-foreground text-sm">{l.code} · {l.issued} · Berlaku {l.effective ?? '—'}</p>
                {l.notes && <p className="whitespace-pre-line text-sm">{l.notes}</p>}
                {l.attachments.map(a => a.available ? <AttachmentPreview key={a.id} name={a.name} url={'/dashboard/disciplinary-preview/managed-letter/' + a.id} />
                    : <p key={a.id} className="text-muted-foreground text-sm">{a.name} · Berkas lama belum tersedia</p>)}
                <div className="flex gap-2"><Button variant="outline" onClick={() => edit(l)}>Edit</Button>
                    <Button variant="ghost" onClick={() => setDeleting(l)}>Hapus</Button></div>
            </div>)}{!view.total && <p className="text-muted-foreground">Belum ada surat.</p>}
        </CardContent></Card>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent className="max-h-[90dvh] overflow-y-auto"><DialogHeader>
            <DialogTitle>{editing ? 'Edit Surat' : 'Tambah Surat'}</DialogTitle><DialogDescription>Isi informasi surat dan lampiran.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post(editing ? '/dashboard/warning-letters/' + editing.id + '/update' : '/dashboard/warning-letters',
                { forceFormData: true, onSuccess: () => setOpen(false) }); }}>
                <Input type="search" aria-label="Cari kasus" placeholder="Cari nama medis atau kode kasus" value={caseQuery} onChange={e=>setCaseQuery(e.target.value)} />
                <label className="grid gap-1 text-sm">Kasus<FormSelect required className={nativeSelectClass()} value={form.data.case_id || ''}
                    onValueChange={selectedValue => form.setData('case_id',Number(selectedValue))}><option value="">Pilih kasus</option>
                    {cases.filter(c=>c.id===form.data.case_id || c.label.toLowerCase().includes(caseQuery.trim().toLowerCase())).map(c => <option key={c.id} value={c.id}>{c.label}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Jenis Surat<FormSelect className={nativeSelectClass()} value={form.data.kind} onValueChange={selectedValue => form.setData('kind',selectedValue)}>
                    {Object.entries(kinds).map(([k,v]) => <option key={k} value={k}>{v}</option>)}</FormSelect></label>
                <div className="grid gap-3 sm:grid-cols-2"><label className="grid gap-1 text-sm">Tanggal Surat<Input type="date" required value={form.data.issued} onChange={e => form.setData('issued',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Tanggal Efektif<Input type="date" value={form.data.effective ?? ''} onChange={e => form.setData('effective',e.target.value || null)} /></label></div>
                <label className="grid gap-1 text-sm">Judul<Input required maxLength={200} value={form.data.title} onChange={e => form.setData('title',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={10000} value={form.data.notes} onChange={e => form.setData('notes',e.target.value)} /></label>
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
                <DialogFooter><Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={v => { if (!v) setDeleting(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus surat?</DialogTitle>
            <DialogDescription>{deleting?.title} dan lampirannya akan dihapus.</DialogDescription></DialogHeader>
            <Button variant="destructive" disabled={remove.processing} onClick={() => { if (deleting) remove.post('/dashboard/warning-letters/' + deleting.id + '/delete', { onSuccess: () => setDeleting(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
