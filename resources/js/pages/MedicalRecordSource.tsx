import { useState } from 'react';
import { Head, Link, useForm } from '@inertiajs/react';

import { AppShell } from '@/components/app-shell/app-shell';
import { StructuredReport } from '@/components/medical/structured-report';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Pair = [string, string];
type Detail = { cells: string[]; meta: Pair[]; info: Pair[]; blocks: Pair[]; sides: Pair[]; documents: string[]; report_html: string;
    detail_error: string | null; team: { role: string; name: string; citizen_id: string }[]; attachments: { label: string; status: string; restored: boolean }[] };

export default function MedicalRecordSource({ detail, code, unit, source_id, local_id, captured_at, can_restore, sections = [] }: {
    detail: Detail; code: string; unit: string; source_id: number; local_id: number | null; captured_at: string; can_restore: boolean;
    sections?: { title: string; fields: [string, string | null][] }[];
}) {
    return <><Head title={code+' · Medical Record Source'} /><AppShell>
        <main className="min-h-full space-y-5 bg-background p-3 sm:p-4 lg:p-6">
            <header className="flex flex-wrap items-start justify-between gap-3">
                <div><h1 className="text-2xl font-semibold">{code}</h1>
                    <p className="text-muted-foreground text-sm">Snapshot EMS2 · {captured_at}</p></div>
                <div className="flex flex-wrap gap-2">
                    <Link className={buttonVariants({ variant: 'outline' })} href={'/dashboard/medical-records/source?unit='+unit}>Kembali</Link>
                    {local_id !== null && <Link className={buttonVariants()} href={'/dashboard/medical-records/'+local_id}>Buka Data Lokal</Link>}
                </div>
            </header>
            {detail.detail_error && <p role="alert" className="rounded-xl border border-amber-300 bg-amber-50 p-3 text-amber-900">
                Detail sumber memiliki kode berbeda. Daftar dipertahankan untuk pemeriksaan.
            </p>}
            <Card><CardContent className="space-y-4">
                <h2 className="font-semibold">Data Pasien</h2>
                <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                    {(detail.info.length ? detail.info.slice(0,7) : [['Nama Pasien',detail.cells[2]],['Citizen ID',detail.cells[4]],['Pekerjaan',detail.cells[3]]]).map(([label,value],i)=>
                        <div key={i}><p className="text-muted-foreground text-sm">{label}</p><p className="whitespace-pre-wrap">{value || '—'}</p></div>)}
                </div>
                {detail.sides.map(([label,value],i)=><div key={i} className="border-t pt-3">
                    <p className="text-muted-foreground text-sm">{label}</p><p className="whitespace-pre-wrap">{value || '—'}</p>
                </div>)}
            </CardContent></Card>
            {detail.team.length > 0 && <Card><CardContent className="space-y-3">
                <h2 className="font-semibold">Tim Medis Sumber</h2>
                {detail.team.map((member, i)=><div key={i}>
                    <p className="text-muted-foreground text-sm">{member.role}</p>
                    <p>{member.name || '—'}</p>
                </div>)}
            </CardContent></Card>}
            {!detail.report_html && sections.length > 0 && <StructuredReport fields={sections.flatMap(section => section.fields)} />}
            {(detail.report_html || (!sections.length && (detail.blocks.length > 0 || detail.info.length > 7))) && <Card><CardContent className="space-y-4">
                <h2 className="font-semibold">Laporan Medis</h2>
                {detail.report_html && <div className="overflow-x-auto [&_h1]:text-xl [&_h2]:mt-5 [&_h2]:font-semibold [&_p]:my-2 [&_ul]:list-disc [&_li]:ml-5"
                    dangerouslySetInnerHTML={{ __html: detail.report_html }} />}
                {!detail.report_html && <StructuredReport fields={[...detail.info.slice(7), ...detail.blocks]} />}
            </CardContent></Card>}
            {detail.documents.length > 0 && <Card><CardContent>
                <h2 className="font-semibold">Dokumen Sumber</h2>
                {detail.attachments.length === 0 && <p className="text-muted-foreground text-sm">Tidak ada berkas yang tersedia pada snapshot.</p>}
                {detail.attachments.map((a,i)=><div key={i} className="mt-3">
                    {a.status === 'copied' || a.restored ? <a className="text-primary hover:underline" target="_blank" rel="noreferrer"
                        href={'/dashboard/medical-records/source/'+source_id+'/documents/'+i+'?unit='+unit}>{a.label} · Berkas {i+1}{a.restored ? ' · Dipulihkan' : ''}</a>
                        : <><p className="text-muted-foreground">{a.label} · Berkas sumber tidak tersedia ({a.status})</p>
                            {can_restore && <RestoreAttachment sourceId={source_id} index={i} unit={unit} />}</>}
                </div>)}
            </CardContent></Card>}
        </main>
    </AppShell></>;
}

function RestoreAttachment({ sourceId, index, unit }: { sourceId: number; index: number; unit: string }) {
    const form = useForm({ file: null as File | null, reason: '' });
    const [open, setOpen] = useState(false);
    if (!open) return <Button type="button" variant="outline" className="mt-2" onClick={() => setOpen(true)}>Pulihkan Lampiran</Button>;
    return <form className="mt-3 grid gap-3 rounded-lg border p-3" onSubmit={e => {
        e.preventDefault();
        form.post(`/dashboard/medical-records/source/${sourceId}/documents/${index}/restore?unit=${unit}`, {
            forceFormData: true, onSuccess: () => { form.reset(); setOpen(false); },
        });
    }}>
        <label className="grid gap-1 text-sm">Foto lampiran
            <Input type="file" accept="image/*" required onChange={e => form.setData('file', e.target.files?.[0] ?? null)} />
        </label>
        <label className="grid gap-1 text-sm">Keterangan dan asal berkas
            <Textarea required maxLength={500} value={form.data.reason} onChange={e => form.setData('reason', e.target.value)} />
        </label>
        {Object.values(form.errors).map((error, i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
        <div className="flex flex-wrap gap-2">
            <Button disabled={form.processing} type="submit">Simpan Pemulihan</Button>
            <Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button>
        </div>
    </form>;
}
