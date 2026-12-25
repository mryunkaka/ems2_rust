import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, useForm } from '@inertiajs/react';
import { ArrowLeft } from 'lucide-react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Card, CardContent } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { positionNames, type PromotionRequest } from './PromotionRequests';

type Operation = { patient_name: string | null; procedure_name: string | null; dpjp: string | null; operation_role: string | null; operation_level: string | null; medical_record_id: number | null; record_code: string | null; has_ktp: boolean; has_mri: boolean };
export default function PromotionRequestDetail({ request: r, operations, can_review, can_delete }: { request: PromotionRequest; operations: Operation[]; can_review: boolean; can_delete: boolean }) {
    const form = useForm({ status: 'approved', note: '' });
    function decide(status: string) {
        if (!window.confirm(status === 'approved' ? 'Setujui pengajuan dan perbarui jabatan?' : 'Tolak pengajuan ini?')) return;
        form.transform(data => ({ ...data, status }));
        form.post(`/dashboard/promotion-requests/${r.id}/decision`, { preserveScroll: true });
    }
    const fields = [
        ['Nama', r.name], ['Jabatan Saat Ini', positionNames[r.position ?? ''] ?? r.position],
        ['Pengajuan', `${positionNames[r.from_position] ?? r.from_position} → ${positionNames[r.to_position] ?? r.to_position}`],
        ['Batch', r.batch], ['Tanggal Masuk', r.joined], ['Tanggal Pengajuan', r.submitted],
        ['Status', r.status], ['Reviewer', r.reviewed_by_name], ['Diproses', r.reviewed], ['Catatan Reviewer', r.reviewer_note],
        ['Persyaratan', r.notes], ['Catatan Duty', r.duty_note], ['Judul Laporan Kasus', r.case_title], ['Laporan Kasus', r.case_subject],
    ];
    return <><Head title="Promotion Request Details" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header className="space-y-2"><Link className="text-primary inline-flex items-center gap-2 text-sm" href="/dashboard/promotion-requests"><ArrowLeft className="size-4" /> Kembali</Link>
                <h1 className="text-2xl font-semibold">Promotion Request Details</h1></header>
            <Card><div className="px-6 pt-5"><h2 className="font-semibold">Detail Pengajuan</h2></div>
                <CardContent className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">{fields.map(([label, value]) =>
                    <div key={label}><p className="text-muted-foreground text-sm">{label}</p><p className="break-words font-medium">{value ?? '—'}</p></div>)}</CardContent></Card>
            <Card><div className="px-6 pt-5"><h2 className="font-semibold">Operasi</h2></div><CardContent className="overflow-x-auto">
                <Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>{['Pasien', 'Prosedur', 'DPJP', 'Peran', 'Jenis', 'Dokumen'].map(c => <TableHead className="whitespace-nowrap p-3" key={c}>{c}</TableHead>)}</TableRow></TableHeader>
                    <TableBody>{operations.map((o, i) => <TableRow className="border-b" key={i}>
                        {[o.patient_name, o.procedure_name, o.dpjp, o.operation_role].map((v, j) => <TableCell className="whitespace-nowrap p-3" key={j}>{v ?? '—'}</TableCell>)}
                        <TableCell className="p-3"><span className={`rounded-full px-2 py-1 ${o.operation_level === 'major' ? 'bg-red-100 text-red-800' : o.operation_level === 'minor' ? 'bg-orange-100 text-orange-800' : 'bg-muted'}`}>{o.operation_level ?? '—'}</span></TableCell>
                        <TableCell className="whitespace-nowrap p-3">{o.medical_record_id ? <div className="flex items-center gap-3">
                            <Link className="text-primary hover:underline" href={`/dashboard/medical-records/${o.medical_record_id}`}>{o.record_code ?? 'Detail'}</Link>
                            {o.has_ktp && <a className="text-primary hover:underline" href={`/dashboard/medical-records/${o.medical_record_id}/documents/ktp/0`} target="_blank" rel="noreferrer">KTP</a>}
                            {o.has_mri && <a className="text-primary hover:underline" href={`/dashboard/medical-records/${o.medical_record_id}/documents/image/0`} target="_blank" rel="noreferrer">MRI</a>}
                        </div> : '—'}</TableCell>
                    </TableRow>)}</TableBody></Table>
                {!operations.length && <p className="text-muted-foreground py-3">Tidak ada operasi tercatat.</p>}
            </CardContent></Card>
            {can_delete && <Card><CardContent>
                <Button variant="destructive" onClick={() => {
                    if (window.confirm('Hapus pengajuan ini secara permanen? Penilaian terkait juga akan dihapus.')) {
                        router.post(`/dashboard/promotion-requests/${r.id}/delete`);
                    }
                }}>Hapus Pengajuan</Button>
            </CardContent></Card>}
            {can_review && <Card><div className="px-6 pt-5"><h2 className="font-semibold">Review Decision</h2></div>
                <CardContent className="space-y-3">
                    <label className="block text-sm font-medium" htmlFor="review-note">Catatan Reviewer</label>
                    <p className="text-muted-foreground text-sm">Persetujuan akan memperbarui jabatan dan nama tampilan tenaga medis.</p>
                    <Textarea id="review-note" maxLength={2000} value={form.data.note} onChange={e => form.setData('note', e.target.value)} placeholder="Catatan untuk pemohon (opsional)" />
                    {Object.values(form.errors).map((error, i) => <p key={i} className="text-destructive text-sm">{error}</p>)}
                    <div className="flex flex-wrap gap-2">
                        <Button disabled={form.processing} onClick={() => decide('approved')}>Setujui</Button>
                        <Button variant="destructive" disabled={form.processing} onClick={() => decide('rejected')}>Tolak</Button>
                    </div>
                </CardContent></Card>}
        </main>
    </AppShell></>;
}
