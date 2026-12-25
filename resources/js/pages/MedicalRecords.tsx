import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { FilePlus2, Pencil, Search, Stethoscope, Trash2 } from 'lucide-react';

import { PageHeading } from '@/components/reui/page-heading';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type MedicalRecordRow = {
    id: number;
    source_id: number | null;
    record_code: string;
    created_at: string | null;
    patient_name: string;
    patient_occupation: string | null;
    patient_citizen_id: string | null;
    patient_gender: string | null;
    doctor_name: string | null;
    assistant_names: string | null;
    creator_name: string | null;
    operasi_type: string;
    jenis_operasi: string | null;
    can_modify: boolean;
};

export default function MedicalRecords({ records, search, from, to, page, has_next, default_period, unit, can_choose_unit }: {
    records: MedicalRecordRow[]; search: string; from: string; to: string; page: number; has_next: boolean; default_period: boolean;
    unit: string; can_choose_unit: boolean;
}) {
    function pageUrl(next: number) {
        const query = new URLSearchParams({ search, unit, page: String(next) });
        if (!default_period) {
            query.set('from', from);
            query.set('to', to);
        }
        return '/dashboard/medical-records?' + query.toString();
    }
    return (
        <>
            <Head title="Medical Records" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <PageHeading icon={<Stethoscope className="size-6" aria-hidden="true" />}
                        organization={unit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'} title="Medical Records"
                        description="Search patient records and review recorded procedures."
                        actions={<>
                            <Link className={buttonVariants({ variant: 'outline' })} href={'/dashboard/medical-records/source?unit=' + unit}>Snapshot EMS2</Link>
                            <Button render={<Link href="/dashboard/medical-records/create" />}><FilePlus2 /> Tambah Rekam Medis</Button>
                        </>} />

                    <Card className="gap-0 overflow-hidden py-0">
                        <CardContent className="border-b p-4 sm:p-5">
                            <form method="get" action="/dashboard/medical-records" className="grid gap-3 sm:grid-cols-2 xl:grid-cols-[minmax(16rem,1fr)_auto_auto_auto_auto] xl:items-end">
                                <label className="grid gap-1.5 text-sm font-medium">Cari data
                                    <div className="relative"><Search className="text-muted-foreground absolute top-2.5 left-3 size-4" /><Input name="search" defaultValue={search} placeholder="Nama, nomor rekam medis, dokter..." className="pl-9" /></div>
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">Dari tanggal<Input type="date" name="from" defaultValue={from} /></label>
                                <label className="grid gap-1.5 text-sm font-medium">Sampai tanggal<Input type="date" name="to" defaultValue={to} /></label>
                                {can_choose_unit && <label className="grid gap-1.5 text-sm font-medium">Unit
                                    <FormSelect name="unit" defaultValue={unit} className={nativeSelectClass()}>
                                        <option value="roxwood">Roxwood</option><option value="alta">Alta</option>
                                    </FormSelect>
                                </label>}
                                <Button type="submit" variant="outline"><Search /> Cari</Button>
                                <Button type="button" variant="ghost" render={<Link href="/dashboard/medical-records" />}>Reset</Button>
                            </form>
                            <p className="text-muted-foreground mt-3 text-xs">
                                {default_period ? 'Menampilkan 7 hari terakhir. Cari tanpa tanggal untuk menelusuri seluruh riwayat.' : 'Pencarian tanpa tanggal mencakup seluruh riwayat.'}
                            </p>
                        </CardContent>
                        <CardContent className="p-0">
                            <div className="max-w-full min-w-0">
                                <Table className="w-full min-w-[2200px] table-auto border-collapse text-left text-sm">
                                    <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300">
                                        <TableRow>{[
                                            ['Tanggal Dibuat', 'min-w-40'], ['No. Rekam Medis', 'min-w-56'], ['Nama Pasien', 'min-w-60'],
                                            ['Pekerjaan', 'min-w-40'], ['Citizen ID', 'min-w-48'], ['Jenis Kelamin', 'min-w-36'],
                                            ['Dokter DPJP', 'min-w-56'], ['Asisten', 'min-w-72'], ['Diinput Oleh', 'min-w-56'],
                                            ['Jenis Operasi', 'min-w-72'], ['Aksi', 'min-w-40'],
                                        ].map(([heading, width]) => <TableHead key={heading} className={`${width} whitespace-nowrap border-b border-r px-3 py-3 last:border-r-0`}>{heading}</TableHead>)}</TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {records.map((record) => <TableRow key={record.id} className="border-b last:border-b-0 hover:bg-muted/40">
                                            <TableCell className="min-w-40 whitespace-nowrap px-3 py-3">{record.created_at ?? '—'}</TableCell>
                                            <TableCell className="min-w-56 whitespace-nowrap px-3 py-3 font-medium"><Link className="text-primary hover:underline" href={record.source_id === null ? `/dashboard/medical-records/${record.id}` : `/dashboard/medical-records/source/${record.source_id}?unit=${unit}`}>{record.record_code}</Link>
                                                {record.source_id !== null && <span className="text-muted-foreground ml-2 text-xs">Snapshot EMS2</span>}</TableCell>
                                            <TableCell className="min-w-60 whitespace-nowrap px-3 py-3 font-semibold">{record.patient_name}</TableCell>
                                            <TableCell className="min-w-40 whitespace-nowrap px-3 py-3">{record.patient_occupation ?? '—'}</TableCell>
                                            <TableCell className="min-w-48 whitespace-nowrap px-3 py-3">{record.patient_citizen_id ?? '—'}</TableCell>
                                            <TableCell className="min-w-36 whitespace-nowrap px-3 py-3"><span className={record.patient_gender === 'Perempuan' ? 'font-semibold text-rose-700 dark:text-rose-300' : record.patient_gender === 'Laki-laki' ? 'font-semibold text-sky-700 dark:text-sky-300' : 'text-muted-foreground'}>{record.patient_gender ?? '—'}</span></TableCell>
                                            <TableCell className="min-w-56 whitespace-nowrap px-3 py-3">{record.doctor_name ?? '—'}</TableCell>
                                            <TableCell className="min-w-72 whitespace-nowrap px-3 py-3">{record.assistant_names ?? '—'}</TableCell>
                                            <TableCell className="min-w-56 whitespace-nowrap px-3 py-3">{record.creator_name ?? '—'}</TableCell>
                                            <TableCell className="min-w-72 whitespace-nowrap px-3 py-3">{record.operasi_type === 'unknown' ? '—' : <span className={`inline-flex rounded-full px-2.5 py-1 text-xs font-semibold ${record.operasi_type === 'major' ? 'bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-200' : 'bg-orange-100 text-orange-800 dark:bg-orange-950 dark:text-orange-200'}`}>{record.operasi_type === 'major' ? 'Mayor' : 'Minor'}</span>}<span className="ml-2">{record.jenis_operasi ?? ''}</span></TableCell>
                                            <TableCell className="min-w-40 whitespace-nowrap px-3 py-3"><div className="flex items-center gap-3"><Link className="text-primary hover:underline" href={record.source_id === null ? `/dashboard/medical-records/${record.id}` : `/dashboard/medical-records/source/${record.source_id}?unit=${unit}`}>Detail</Link>
                                                {record.can_modify && <><Link className="text-primary hover:underline" href={`/dashboard/medical-records/${record.id}/edit`} aria-label={`Edit ${record.record_code}`}><Pencil className="size-4" /></Link>
                                                    <Button variant="link" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-destructive hover:underline" aria-label={`Hapus ${record.record_code}`} onClick={() => { if (window.confirm(`Hapus rekam medis ${record.record_code} milik ${record.patient_name}?`)) router.post(`/dashboard/medical-records/${record.id}/delete`); }}><Trash2 className="size-4" /></Button></>}</div></TableCell>
                                        </TableRow>)}
                                        {records.length === 0 && <TableRow><TableCell colSpan={11} className="text-muted-foreground px-4 py-14 text-center">Tidak ada rekam medis yang cocok dengan filter ini.</TableCell></TableRow>}
                                    </TableBody>
                                </Table>
                            </div>
                            <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-3 border-t px-4 py-3 text-sm">
                                <span>{records.length} data ditampilkan · Halaman {page}</span>
                                <div className="flex gap-2">
                                    {page > 1 && <Button variant="outline" render={<Link href={pageUrl(page - 1)} />}>Sebelumnya</Button>}
                                    {has_next && <Button variant="outline" render={<Link href={pageUrl(page + 1)} />}>Berikutnya</Button>}
                                </div>
                            </div>
                        </CardContent>
                    </Card>
                </main>
            </AppShell>
        </>
    );
}
