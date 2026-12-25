import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { PageSizeSelect } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link } from '@inertiajs/react';
import { useMemo, useState } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { AttachmentPreview } from '@/components/attachment-preview';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Medic = { id: number; name: string; citizen_id: string | null; phone: string | null; gender: string | null;
    registration: string | null; requirements: string; position: string; batch: number | null; status: string; joined: string | null; tenure: number | null; documents: string[]; document_labels: { label: string; key: string }[]; export_cells?: string[] };
const columns = ['No', 'Nama', 'NIK', 'No. HP', 'Jenis Kelamin', 'Jabatan', 'Batch', 'Status', 'Tanggal Masuk', 'Tenure (Hari)', 'Dokumen'] as const;
const statusOrder: Record<string, number> = { Available: 1, 'On Leave': 2, 'Scheduled Leave': 3, Cuti: 2, Resign: 4, Resigned: 4, 'Tidak Aktif': 5, Inactive: 5 };
const positions: Record<string, string> = { trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Asst',
    general_practitioner: 'Dokter Umum', specialist: 'Dokter Spesialis' };
function date(value: string | null) {
    if (!value) return '—';
    const parsed = new Date(value + 'T12:00:00');
    return Number.isNaN(parsed.getTime()) ? value : new Intl.DateTimeFormat('id-ID', { day: '2-digit', month: 'short', year: '2-digit' }).format(parsed);
}
export default function SpecialistMedics({ medics, unit, can_choose_unit, source, source_count, captured_at, position: initialPosition, search: initialSearch }: {
    medics: Medic[]; unit: string; can_choose_unit: boolean; source: boolean; source_count: number; captured_at: string | null; position: string; search: string
}) {
    const [position, setPosition] = useState(initialPosition || 'all');
    const [search, setSearch] = useState(initialSearch);
    const [page, setPage] = useState(1);
    const [pageSize, setPageSize] = useState(10);
    const [sort, setSort] = useState<{ column: number; ascending: boolean }>({ column: 7, ascending: true });
    const cells = (m: Medic): (string | number | null)[] => [
        m.id, m.name, m.citizen_id, m.phone, m.gender, positions[m.position] ?? m.position,
        m.batch, m.export_cells?.[8] ?? m.status, m.joined, m.tenure, m.documents.join(' · '),
    ];
    const rows = useMemo(() => {
        const filtered = medics.filter(m => (position === 'all' || m.position === position) &&
            [m.name, m.citizen_id, m.phone].some(v => v?.toLowerCase().includes(search.trim().toLowerCase())));
        return filtered.sort((a, b) => {
            const av = cells(a)[sort.column], bv = cells(b)[sort.column];
            let comparison: number;
            if (sort.column === 7) comparison = (statusOrder[String(av)] ?? 99) - (statusOrder[String(bv)] ?? 99);
            else if (typeof av === 'number' && typeof bv === 'number') comparison = av - bv;
            else comparison = String(av ?? '').localeCompare(String(bv ?? ''), 'id', { numeric: true });
            return (sort.ascending ? comparison : -comparison) ||
                (sort.column === 7 ? (a.tenure ?? 0) - (b.tenure ?? 0) : 0) ||
                a.name.localeCompare(b.name, 'id') || a.id - b.id;
        });
    }, [medics, position, search, sort]);
    const pageCount = Math.max(1, Math.ceil(rows.length / pageSize));
    const currentPage = Math.min(page, pageCount);
    const visible = rows.slice((currentPage - 1) * pageSize, currentPage * pageSize);
    function changeSort(column: number) {
        setSort(previous => ({ column, ascending: previous.column === column ? !previous.ascending : true }));
        setPage(1);
    }
    const summary = useMemo(() => {
        const filtered = medics.filter(m => position === 'all' || m.position === position);
        const status = (m: Medic) => m.export_cells?.[8] ?? m.status;
        return {
            total: filtered.length,
            available: filtered.filter(m => status(m) === 'Available').length,
            leave: filtered.filter(m => ['On Leave', 'Scheduled Leave', 'Cuti'].includes(status(m))).length,
        };
    }, [medics, position]);
    const exportQuery = new URLSearchParams({ view: source ? 'source' : 'local', unit });
    if (position !== 'all') exportQuery.set('position', position);
    if (search.trim()) exportQuery.set('search', search.trim());
    function exportCsv() {
        const cell = (value: unknown) => {
            const text = String(value ?? '');
            const safe = /^[\s]*[=+@\-\t\r]/.test(text) ? "'" + text : text;
            return '"' + safe.replaceAll('"', '""') + '"';
        };
        const lines = [['Nama','Nomor Induk RS','NIK','No. HP','Jenis Kelamin','Jabatan','Batch','Status','Tanggal Masuk','Tenure','Kelengkapan Syarat','Dokumen'],
            ...rows.map(m => [m.name,m.registration,m.citizen_id,m.phone,m.gender,positions[m.position] ?? m.position,m.batch,m.status,m.joined,m.tenure,m.requirements,m.documents.join(' · ')])];
        const url = URL.createObjectURL(new Blob(['\uFEFF' + lines.map(row => row.map(cell).join(',')).join('\r\n')], { type: 'text/csv;charset=utf-8' }));
        const a = document.createElement('a');
        a.href = url; a.download = 'specialist-medical-staff.csv'; a.click();
        URL.revokeObjectURL(url);
    }
    return <><Head title="Specialist Medical Staff" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">Specialist Medical Staff</h1>
                <p className="text-muted-foreground text-sm">Daftar tenaga medis, status operasional, dan kelengkapan dokumen.</p></header>
            {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                {['roxwood', 'alta'].map(option => <Link key={option} href={'/dashboard/specialist-medics?' + new URLSearchParams({ unit: option, view: source ? 'source' : 'local' })}
                    className={buttonVariants({ variant: unit === option ? 'default' : 'outline' })}>{option === 'alta' ? 'Alta' : 'Roxwood'}</Link>)}
            </nav>}
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-3">
                {[['Unit Aktif', unit], ['Total Medis', summary.total], ['Available', summary.available],
                  ['Cuti', summary.leave]].map(([label, value]) =>
                    <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-xl font-semibold">{value}</p></CardContent></Card>)}
            </div>
            <Card><CardContent className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2"><h2 className="font-semibold">Daftar Medis (Read-Only)</h2>
                    <div className="flex flex-wrap gap-2">
                        <a className={buttonVariants({ variant: 'outline' })} href={'/dashboard/specialist-medics/export?' + exportQuery.toString()}>Export Excel</a>
                        <Button variant="outline" onClick={exportCsv}>Export CSV</Button>
                    </div>
                </div>
                <div className="flex flex-wrap gap-2">
                    <Link href={`/dashboard/specialist-medics?view=local&unit=${encodeURIComponent(unit)}`} className={buttonVariants({ variant: source ? 'outline' : 'default' })}>Data lokal</Link>
                    <Link href={`/dashboard/specialist-medics?view=source&unit=${encodeURIComponent(unit)}`} className={buttonVariants({ variant: source ? 'default' : 'outline' })}>Snapshot EMS2 ({source_count})</Link>
                </div>
                {source && <p className="text-muted-foreground text-sm">Snapshot sumber {captured_at ?? '—'}. Data lokal tetap tersedia di tab Data lokal.</p>}
                <div className="flex flex-wrap gap-2">{[['all', 'Semua'], ...Object.entries(positions)].map(([key, label]) =>
                    <Button key={key} variant={position === key ? 'default' : 'outline'} onClick={() => { setPosition(key); setPage(1); }}>{label}</Button>)}</div>
                <Input placeholder="Cari nama, NIK, atau nomor HP" value={search} onChange={e => { setSearch(e.target.value); setPage(1); }} />
                <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                    {columns.map((column, index) => <TableHead className="whitespace-nowrap p-3" key={column}
                        aria-sort={sort.column === index ? (sort.ascending ? 'ascending' : 'descending') : 'none'}>
                        <Button variant="ghost" type="button" onClick={() => changeSort(index)} className="h-auto min-w-0 justify-start whitespace-normal p-0 inline-flex items-center gap-1">
                            {column}<span aria-hidden="true" className="text-muted-foreground">{sort.column === index ? (sort.ascending ? <SortArrowUp aria-hidden className="size-3.5 opacity-70" /> : <SortArrowDown aria-hidden className="size-3.5 opacity-70" />) : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span>
                        </Button>
                    </TableHead>)}
                </TableRow></TableHeader><TableBody>{visible.map((m, i) => <TableRow className="border-b" key={m.id}>
                    {cells(m).map((value, column) => <TableCell className="whitespace-nowrap p-3" key={column}>
                        {column === 0 ? (currentPage - 1) * pageSize + i + 1 :
                            column === 8 ? date(m.joined) :
                            column === 10 && m.document_labels.length > 0 ? <div className="flex flex-wrap gap-3">
                                {m.document_labels.map((document, index) => <AttachmentPreview key={document.key} name={document.label}
                                    url={'/dashboard/specialist-medics/documents/' + m.id + '/' + index + '?' +
                                        new URLSearchParams({ unit, key: document.key, view: source ? 'source' : 'local' })} />)}
                            </div> :
                            column === 7 ? <span className={`rounded-full px-2 py-1 text-xs font-medium ${
                                value === 'Available' ? 'bg-emerald-100 text-emerald-800' :
                                ['On Leave', 'Cuti'].includes(String(value)) ? 'bg-amber-100 text-amber-800' :
                                value === 'Scheduled Leave' ? 'bg-sky-100 text-sky-800' :
                                ['Resign', 'Resigned'].includes(String(value)) ? 'bg-red-100 text-red-800' : 'bg-muted text-muted-foreground'
                            }`}>{value}</span> :
                            value === '' || value == null ? '—' : value}
                    </TableCell>)}
                </TableRow>)}</TableBody></Table>{!rows.length && <p className="text-muted-foreground p-4">Tidak ada data.</p>}</div>
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <label className="flex items-center gap-2 text-sm">Tampilkan
                        <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(1); }} /> data
                    </label>
                    <div className="flex flex-wrap items-center gap-2">
                        <span className="text-muted-foreground text-sm">{rows.length} data · Halaman {currentPage} dari {pageCount}</span>
                        <Button variant="outline" disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)}>Sebelumnya</Button>
                        <Button variant="outline" disabled={currentPage >= pageCount} onClick={() => setPage(currentPage + 1)}>Berikutnya</Button>
                    </div>
                </div>
            </CardContent></Card>
        </main></AppShell></>;
}
