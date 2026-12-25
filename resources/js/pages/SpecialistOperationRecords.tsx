import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { ArrowUpRight, Search } from 'lucide-react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Row = {
    id: number | null;
    code: string;
    title: string | null;
    patient: string | null;
    gender: string | null;
    citizen: string | null;
    occupation: string | null;
    created: string;
    role: string;
    doctor: string | null;
    doctor_position: string | null;
    assistants: string | null;
    kind: string | null;
};
type Props = {
    medic: number;
    medic_name: string;
    position: string | null;
    division: string | null;
    search: string;
    rows: Row[];
    source: boolean;
};

export default function SpecialistOperationRecords({ medic, medic_name, position, division, search, rows, source }: Props) {
    const [query, setQuery] = useState(search);
    const path = '/dashboard/specialist-operations/' + (source ? 'source-medics/' : 'medics/') + medic;
    const count = (role: string) => rows.filter((row) => row.role.includes(role)).length;
    const major = rows.filter((row) => row.kind === 'major').length;
    const headers = source
        ? ['No. Rekam Medis', 'Pasien', 'Tanggal', 'Peran', 'Jenis Operasi', 'Detail']
        : ['Judul Operasi', 'Nama Pasien', 'Tanggal Operasi', 'Sebagai', 'DPJP', 'Asisten', 'No. Rekam Medis', 'Citizen ID', 'Pekerjaan', 'Jenis Operasi', 'Detail'];

    const list = useTableView([...rows].sort((a,b)=>(a.patient ?? '').localeCompare(b.patient ?? '','id')),{
        'Judul Operasi':r=>r.title,'Nama Pasien':r=>r.patient,Pasien:r=>r.patient,
        'Tanggal Operasi':r=>r.created,Tanggal:r=>r.created,Sebagai:r=>r.role,Peran:r=>r.role,
        DPJP:r=>r.doctor,Asisten:r=>r.assistants,'No. Rekam Medis':r=>r.code,
        'Citizen ID':r=>r.citizen,Pekerjaan:r=>r.occupation,'Jenis Operasi':r=>r.kind,
    },10,{key:source?'Tanggal':'Tanggal Operasi',descending:true});

    function applySearch(value: string) {
        router.get(path, value.trim() ? { search: value.trim() } : {});
    }

    return (
        <>
            <Head title="Specialist Operation Records" />
            <AppShell>
                <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <header className="flex flex-wrap items-center justify-between gap-3">
                        <div>
                            <h1 className="text-2xl font-semibold">Specialist Operation Records</h1>
                            <p className="text-muted-foreground text-sm">Daftar operasi, peran, dan tim medis tenaga terpilih.</p>
                        </div>
                        <Link className={buttonVariants({ variant: 'outline' })} href="/dashboard/specialist-operations">Kembali ke Rekap</Link>
                    </header>
                    <Card>
                        <CardContent>
                            <h2 className="text-xl font-semibold">{medic_name}</h2>
                            <p className="text-muted-foreground text-sm">{[position, division].filter(Boolean).join(' · ') || '—'}</p>
                            <p className="text-muted-foreground mt-2 text-sm">Total rekam medis operasi: <strong>{rows.length}</strong></p>
                        </CardContent>
                    </Card>
                    <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                        {[
                            ['Total Rekam Medis', rows.length],
                            ['Sebagai DPJP', count('DPJP')],
                            ['Sebagai Asisten', count('Asisten')],
                            ['Mayor / Minor', major + ' / ' + (rows.length - major)],
                        ].map(([label, value]) => (
                            <Card key={label}>
                                <CardContent>
                                    <p className="text-muted-foreground text-sm">{label}</p>
                                    <p className="text-xl font-semibold">{value}</p>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                    <Card>
                        <CardContent className="space-y-4">
                            <form className="flex flex-wrap gap-2" onSubmit={(event) => { event.preventDefault(); applySearch(query); }}>
                                <Input className="min-w-0 flex-1 basis-52" aria-label="Cari riwayat operasi" placeholder="Cari operasi, pasien, tim, atau nomor rekam medis..." value={query} onChange={(event) => setQuery(event.target.value)} />
                                <Button type="submit"><Search className="size-4" />Cari</Button>
                                {search && <Button type="button" variant="outline" onClick={() => { setQuery(''); applySearch(''); }}>Reset</Button>}
                            </form>
                            <h2 className="font-semibold">Riwayat Rekam Medis Operasi</h2>
                            <TablePagination {...list} />
                            <div className="min-w-0 rounded-xl border">
                                <Table className="w-full text-left text-sm">
                                    <TableHeader className="bg-muted"><TableRow>
                                        {headers.map((header) => <SortHeading key={header} label={header} column={header==='Detail'?undefined:header} sort={list.sort} onSort={list.changeSort} />)}
                                    </TableRow></TableHeader>
                                    <TableBody>
                                        {list.rows.map((row, index) => (
                                            <TableRow key={row.id ?? row.code + index} className="border-t">
                                                {source ? (
                                                    [row.code, row.patient, row.created, row.role].map((value, i) => <TableCell key={i} className="whitespace-nowrap p-3">{value || '—'}</TableCell>)
                                                ) : (
                                                    <>
                                                        <TableCell className="whitespace-nowrap p-3 font-medium">{row.title || '—'}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.patient || '—'}<div className="text-muted-foreground text-xs">{row.gender}</div></TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.created || '—'}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.role}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.doctor || '—'}<div className="text-muted-foreground text-xs">{row.doctor_position}</div></TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.assistants || '—'}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3 font-medium">{row.code}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.citizen || '—'}</TableCell>
                                                        <TableCell className="whitespace-nowrap p-3">{row.occupation || '—'}</TableCell>
                                                    </>
                                                )}
                                                <TableCell className="whitespace-nowrap p-3">
                                                    <span className={row.kind === 'major' ? 'rounded-full bg-red-100 px-2 py-1 text-red-800 dark:bg-red-950 dark:text-red-200' : 'rounded-full bg-orange-100 px-2 py-1 text-orange-800 dark:bg-orange-950 dark:text-orange-200'}>
                                                        {row.kind === 'major' ? 'Mayor' : 'Minor'}
                                                    </span>
                                                </TableCell>
                                                <TableCell className="p-3">{row.id ? <Link aria-label={'Lihat detail ' + row.code} className={buttonVariants({ variant: 'outline', size: 'sm' })} href={'/dashboard/medical-records/' + row.id}><ArrowUpRight className="size-4" />Detail</Link> : '—'}</TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                                {!rows.length && <p className="text-muted-foreground p-4">Belum ada rekam medis yang cocok.</p>}
                            </div>
                        </CardContent>
                    </Card>
                </main>
            </AppShell>
        </>
    );
}
