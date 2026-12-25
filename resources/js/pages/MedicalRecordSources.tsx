import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link } from '@inertiajs/react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Row = { source_id: number; code: string; cells: string[]; has_detail: boolean };

export default function MedicalRecordSources({ records, unit, can_choose_unit, search, from, to, page, has_next, default_period }: {
    records: Row[]; unit: string; can_choose_unit: boolean; search: string; from: string; to: string;
    page: number; has_next: boolean; default_period: boolean;
}) {
    function pageUrl(next: number) {
        const query = new URLSearchParams({ unit, search, page: String(next) });
        if (!default_period) {
            query.set('from', from);
            query.set('to', to);
        }
        return '/dashboard/medical-records/source?' + query;
    }
    return <><Head title="Medical Record Source" /><AppShell>
        <main className="min-h-full space-y-5 bg-background p-3 sm:p-4 lg:p-6">
            <header className="flex flex-wrap items-start justify-between gap-3">
                <div><h1 className="text-2xl font-semibold">Medical Record Source</h1>
                    <p className="text-muted-foreground text-sm">Snapshot EMS2 untuk pemeriksaan data. Baca saja.</p></div>
                <Link className={buttonVariants({ variant: 'outline' })} href="/dashboard/medical-records">Data Lokal</Link>
            </header>
            <Card><CardContent className="space-y-4">
                <form method="get" className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
                    <label className="grid gap-1 text-sm">Cari<Input name="search" defaultValue={search} placeholder="Pasien, kode, DPJP..." /></label>
                    <label className="grid gap-1 text-sm">Dari<Input type="date" name="from" defaultValue={from} /></label>
                    <label className="grid gap-1 text-sm">Sampai<Input type="date" name="to" defaultValue={to} /></label>
                    {can_choose_unit && <label className="grid gap-1 text-sm">Unit
                        <FormSelect name="unit" defaultValue={unit} className={nativeSelectClass()}>
                            <option value="roxwood">Roxwood</option><option value="alta">Alta</option>
                        </FormSelect>
                    </label>}
                    <Button type="submit" variant="outline" className="self-end">Cari</Button>
                </form>
                <p className="text-muted-foreground text-xs">{default_period ? 'Periode awal tujuh hari. Cari tanpa tanggal untuk seluruh riwayat.' : 'Hasil mengikuti filter pencarian.'}</p>
                <div className="min-w-0"><Table className="w-full border-collapse text-left text-sm">
                    <TableHeader className="bg-muted"><TableRow>{['Tanggal','No. Rekam Medis','Pasien','Pekerjaan','Citizen ID','Jenis Kelamin','DPJP','Asisten','Diinput Oleh','Jenis Operasi','Aksi'].map(h=>
                        <TableHead key={h} className="whitespace-nowrap border-b p-3">{h}</TableHead>)}</TableRow></TableHeader>
                    <TableBody>{records.map(r=><TableRow key={r.source_id} className="border-b">
                        {r.cells.slice(0,10).map((v,i)=><TableCell key={i} className="whitespace-nowrap p-3">{v || '—'}</TableCell>)}
                        <TableCell className="p-3"><Link className="text-primary" href={'/dashboard/medical-records/source/'+r.source_id+'?unit='+unit}>
                            {r.has_detail ? 'Detail' : 'Periksa daftar'}</Link></TableCell>
                    </TableRow>)}</TableBody>
                </Table>{!records.length && <p className="p-4 text-muted-foreground">Tidak ada data yang cocok.</p>}</div>
                <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                    <span>Halaman {page} · {records.length} data</span>
                    <div className="flex gap-2">
                        {page > 1 && <Link className={buttonVariants({ variant: 'outline' })} href={pageUrl(page-1)}>Sebelumnya</Link>}
                        {has_next && <Link className={buttonVariants({ variant: 'outline' })} href={pageUrl(page+1)}>Berikutnya</Link>}
                    </div>
                </div>
            </CardContent></Card>
        </main></AppShell></>;
}
