import { FormSelect } from '@/components/form-select';
import { PageSizeSelect } from '@/components/table-pagination';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { Network, Table2, ChevronRight, Activity, ArrowUpDown, ChevronDown, ChevronUp, Search, Stethoscope, Users } from 'lucide-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { PageHeading } from '@/components/reui/page-heading';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { TooltipProvider } from '@/components/ui/tooltip';

type RosterMember = {
    has_photo: boolean;
    id: number;
    full_name: string;
    position: string;
    position_label: string;
    division: string | null;
    role: string | null;
    joined_at: string | null;
    status: string;
    status_detail: string;
    tenure: string;
    duty_hours: string;
    batch: number | null;
    pharmacy_transactions: number;
    pharmacy_sales: number;
    pharmacy_bonus_60: number;
    medical_transactions: number;
    assistant_minor: number;
    assistant_major: number;
    dpjp_minor: number;
    dpjp_major: number;
    paramedic_class: boolean;
    co_asst_class: boolean;
    heli_certificate: boolean;
    leave_total: number;
    leave_approved: number;
    leave_pending: number;
    disciplinary_cases: number;
    disciplinary_points: number;
};

type MedicalDirectoryData = {
    summary: {
        total_all: number;
        doctors: number;
        specialists: number;
        paramedics: number;
        co_asst: number;
        trainees: number;
        medics_with_cases: number;
        disciplinary_cases: number;
    };
    staff: RosterMember[];
};

type MedicalRecordHistory = {
    id: number;
    record_code: string;
    patient_name: string;
    doctor_name: string;
    operation_type: string;
    operation_name: string | null;
    created_at: string | null;
    role: string;
};

const numberFormat = new Intl.NumberFormat('id-ID');

const levels = ['Direktur', 'Wakil Direktur', 'Manajemen', 'Dokter', 'Co.Ass', 'Paramedis', 'Trainee', 'Nonaktif dan resign'];
const ranks = ['head manager', 'manager', 'lead manager', 'staff manager', 'assistant manager', 'assisten manager', 'probation manager'];
function roleOf(m: RosterMember) {
    return (m.role ?? '').trim().toLowerCase().replaceAll('_', ' ');
}
function levelOf(m: RosterMember) {
    if (['Inactive', 'Resigned'].includes(m.status)) return 7;
    const role = roleOf(m);
    if (role === 'director') return 0;
    if (role === 'vice director') return 1;
    if (ranks.includes(role)) return 2;
    return ({ co_asst: 4, paramedic: 5, trainee: 6 } as Record<string, number>)[m.position] ?? 3;
}

function Portrait({ member, unit, large = false }: { member: RosterMember; unit: string; large?: boolean }) {
    const [failed, setFailed] = useState(false);
    const initials = member.full_name.replace(/^dr[.]?\s+/i, '').split(',')[0].split(/\s+/).slice(0,2).map(part => part[0]).join('');
    const style = (large ? 'size-20 text-xl' : 'size-12 text-sm') + ' shrink-0 rounded-full ring-2 ring-background shadow-sm';
    return member.has_photo && !failed
        ? <img alt="" loading="lazy" className={style + ' object-cover'} src={`/dashboard/medical-directory/${member.id}/photo?unit=${unit}`} onError={() => setFailed(true)} />
        : <span aria-hidden className={style + ' grid place-items-center bg-primary/10 font-semibold uppercase text-primary'}>{initials}</span>;
}

const divisionOrder = ['Human Resource (HR)', 'Komdis', 'Medical Affair', 'General Affair'];
function divisionOf(m: RosterMember) {
    const name = m.division?.trim() || 'Belum ditentukan';
    const key = name.toLowerCase().replace(/^(divisi|devisi|division) /, '');
    if (['hr','human resource','human resources'].includes(key)) return divisionOrder[0];
    if (['comdis','komdis','disciplinary committee','discipline committee','disiplin committee','disiplin committe'].includes(key)) return divisionOrder[1];
    if (['medical affair','medical affairs','ma'].includes(key)) return divisionOrder[2];
    if (['general affair','general affairs','ga'].includes(key)) return divisionOrder[3];
    return name;
}

type Profile = { personal: boolean; payroll: boolean; paid: number | null; phone: string | null; birth: string | null; citizen: string | null };
function ProfileDetails({ m, unit }: { m: RosterMember; unit: string }) {
    const [info, setInfo] = useState<Profile | null>(null);
    const [error, setError] = useState(false);
    useEffect(() => {
        const controller = new AbortController();
        fetch(`/dashboard/medical-directory/${m.id}/profile?unit=${unit}`, {
            headers: { Accept: 'application/json' }, signal: controller.signal, cache: 'no-store'
        }).then(async response => {
            if (!response.ok) throw new Error();
            const data: Profile = await response.json();
            if (!controller.signal.aborted) setInfo(data);
        }).catch(() => { if (!controller.signal.aborted) setError(true); });
        return () => controller.abort();
    }, [m.id, unit]);
    const money = (n: number) => '$' + numberFormat.format(n);
    const fields = [
        ['Divisi', divisionOf(m)], ['Jabatan', m.role], ['Profesi', m.position_label], ['Status', m.status_detail],
        ['Tanggal masuk', m.joined_at], ['Masa kerja', m.tenure], ['Jam duty', m.duty_hours], ['Angkatan', m.batch],
        ...(info?.personal ? [['Citizen ID', info.citizen], ['No. HP IC', info.phone], ['Tanggal lahir IC', info.birth]] : []),
        ['Sertifikat heli', m.heli_certificate ? 'Ada' : 'Belum tercatat']
    ];
    return <div className="mb-5 space-y-4">
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {[
                ...(info?.payroll ? [['Total gaji diterima', info.paid == null ? 'Belum tercatat' : money(info.paid), 'Seluruh periode lunas']] : []),
                ['Penjualan farmasi', money(m.pharmacy_sales), numberFormat.format(m.pharmacy_transactions) + ' transaksi'],
                ['Rekam medis · DPJP', m.medical_transactions, m.dpjp_major + ' mayor · ' + m.dpjp_minor + ' minor'],
                ['Rekam medis · Asisten', m.assistant_major + m.assistant_minor, m.assistant_major + ' mayor · ' + m.assistant_minor + ' minor']
            ].map(([label,value,note]) => <div key={label} className="rounded-xl border bg-muted/30 p-4">
                <p className="text-sm text-muted-foreground">{label}</p><p className="my-1 text-xl font-semibold tabular-nums">{value}</p>
                <p className="text-xs text-muted-foreground">{note}</p></div>)}
        </div>
        <dl className="grid grid-cols-2 gap-4 rounded-xl border p-4 text-sm sm:grid-cols-3 lg:grid-cols-4">
            {fields.map(([label,value]) => <div key={label}><dt className="text-xs text-muted-foreground">{label}</dt>
                <dd className="mt-1 break-words font-medium">{value ?? '—'}</dd></div>)}
        </dl>
        {!info && <p role="status" className="text-sm">{error ? 'Detail profil gagal dimuat. Tutup dan buka kembali profil.' : 'Memuat detail profil…'}</p>}
    </div>;
}

function Structure({ staff, unit, select }: { staff: RosterMember[]; unit: string; select: (m: RosterMember) => void }) {
    if (!staff.length) return <p className="p-8 text-center text-muted-foreground">Tidak ada petugas yang sesuai.</p>;
    return <div className="space-y-7 bg-muted/25 p-4 sm:p-6">
        {levels.map((title, index) => {
            const members = staff.filter(m => levelOf(m) === index).sort((a,b) =>
                ranks.indexOf(roleOf(a)) - ranks.indexOf(roleOf(b)) || a.full_name.localeCompare(b.full_name, 'id'));
            if (!members.length) return null;
            const leader = index < 2;
            const cards = (people: RosterMember[]) => <div className={leader ? 'flex flex-wrap justify-center gap-4' : 'grid gap-3 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4'}>
                {people.map(m => <button key={m.id} type="button" onClick={() => select(m)}
                    className={'group flex min-w-0 items-center gap-3 rounded-2xl border bg-card p-4 shadow-sm transition-colors hover:border-primary/50 focus-visible:ring-2 focus-visible:ring-primary ' +
                        (leader ? 'w-full max-w-sm flex-col border-t-2 border-t-primary text-center' : 'text-left')}>
                    <Portrait member={m} unit={unit} large={leader}/>
                    <span className="min-w-0 space-y-1">
                        <span className="block break-words font-semibold leading-snug group-hover:text-primary">{m.full_name}</span>
                        <span className="block text-xs text-muted-foreground">{[index === 2 && m.role, m.position_label, m.division].filter(Boolean).join(' · ')}</span>
                        {m.status !== 'Active' && <span className="block text-xs font-medium text-muted-foreground">{m.status_detail}</span>}
                    </span>
                    {!leader && <ChevronRight aria-hidden className="ml-auto size-4 shrink-0 text-muted-foreground group-hover:text-primary"/>}
                </button>)}
            </div>;
            if (index === 7) return <details key={title} open={staff.length === members.length}><summary className="mb-3 cursor-pointer font-medium">{title} ({members.length})</summary>{cards(members)}</details>;
            return <section key={title} className="space-y-3">
                <h2 className={'flex items-center gap-2 font-semibold ' + (leader ? 'justify-center text-primary' : '')}>{title}
                    <span className="rounded-full border bg-background px-2 text-xs leading-5 text-muted-foreground">{members.length}</span>
                    {!leader && <span className="grow border-t"/>}
                </h2>
                {index !== 2 ? cards(members) : [...new Set(members.map(divisionOf))]
                    .sort((a,b) => {
                        const order = (v: string) => divisionOrder.includes(v) ? divisionOrder.indexOf(v) : 4;
                        return order(a)-order(b) || a.localeCompare(b,'id');
                    }).map(division => {
                        const people = members.filter(m => divisionOf(m) === division);
                        return <section key={division} className="space-y-3 pb-3">
                            <h3 className="border-l-2 border-primary pl-3 text-sm font-semibold">{division}
                                <span className="ml-2 font-normal text-muted-foreground">{people.length} anggota</span></h3>
                            {cards(people)}
                        </section>;
                    })}
            </section>;
        })}
    </div>;
}

export default function MedicalDirectory({ data, unit, can_choose_unit }: { data: MedicalDirectoryData; unit: string; can_choose_unit: boolean }) {
    const unitName = unit === 'alta' ? 'Alta' : 'Roxwood';
    const [structure, setStructure] = useState(true);
    const [search, setSearch] = useState('');
    const [statusFilter, setStatusFilter] = useState('all');
    const [perPage, setPerPage] = useState(25);
    const [page, setPage] = useState(1);
    const [sort, setSort] = useState<{ key: keyof RosterMember; direction: 'asc' | 'desc' }>({ key: 'full_name', direction: 'asc' });
    const [selectedMedic, setSelectedMedic] = useState<RosterMember | null>(null);
    const [history, setHistory] = useState<MedicalRecordHistory[]>([]);
    const [historyLoading, setHistoryLoading] = useState(false);
    const [historyError, setHistoryError] = useState<string | null>(null);

    useEffect(() => {
        if (!selectedMedic) return;
        const controller = new AbortController();
        setHistory([]);
        setHistoryError(null);
        setHistoryLoading(true);
        fetch(`/dashboard/medical-directory/${selectedMedic.id}/history`, {
            headers: { Accept: 'application/json' },
            signal: controller.signal,
        })
            .then(async (response) => {
                if (!response.ok) throw new Error('Riwayat rekam medis gagal dimuat.');
                return response.json() as Promise<MedicalRecordHistory[]>;
            })
            .then(setHistory)
            .catch((error: unknown) => {
                if (error instanceof DOMException && error.name === 'AbortError') return;
                setHistoryError(error instanceof Error ? error.message : 'Riwayat rekam medis gagal dimuat.');
            })
            .finally(() => setHistoryLoading(false));
        return () => controller.abort();
    }, [selectedMedic]);

    const filteredStaff = useMemo(() => {
        const query = search.trim().toLocaleLowerCase();
        const result = data.staff.filter((member) => {
            const matchSearch = !query || [divisionOf(member), levels[levelOf(member)], member.full_name, member.division, member.role, member.position_label, member.status]
                .some((value) => value?.toLocaleLowerCase().includes(query));
            return matchSearch && (statusFilter === 'all' || member.status === statusFilter);
        });
        return result.sort((a, b) => {
            const left = a[sort.key];
            const right = b[sort.key];
            const compared = typeof left === 'number' && typeof right === 'number'
                ? left - right
                : String(left ?? '').localeCompare(String(right ?? ''), 'id', { numeric: true, sensitivity: 'base' });
            return sort.direction === 'asc' ? compared : -compared;
        });
    }, [data.staff, search, sort, statusFilter]);
    const pageCount = Math.max(1, Math.ceil(filteredStaff.length / perPage));
    const currentPage = Math.min(page, pageCount);
    const visibleStaff = filteredStaff.slice((currentPage - 1) * perPage, currentPage * perPage);

    function changeSort(key: keyof RosterMember) {
        setSort((current) => current.key === key
            ? { key, direction: current.direction === 'asc' ? 'desc' : 'asc' }
            : { key, direction: 'asc' });
    }

    return (
        <>
            <Head title={`${unitName} Direktori Medis`} />
            <TooltipProvider>
                <AppShell>
                    <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                        <PageHeading icon={<Stethoscope className="size-6" aria-hidden="true" />}
                            organization={unitName + ' Hospital'} title={unitName + ' Direktori Medis'}
                            description="Pilih petugas untuk melihat profil, penjualan farmasi, dan rekam medis." />

                        {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                            {['roxwood', 'alta'].map((option) => <Button key={option} type="button" variant={unit === option ? 'default' : 'outline'}
                                aria-current={unit === option ? 'page' : undefined}
                                onClick={() => { setSelectedMedic(null); setPage(1); router.get('/dashboard/medical-directory', { unit: option }); }}>
                                {option === 'alta' ? 'Alta' : 'Roxwood'}
                            </Button>)}
                        </nav>}

                        {!structure && <section className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                            <SummaryCard label="Total Medis" value={data.summary.total_all} icon={<Users />} />
                            <SummaryCard label="Total Dokter" value={data.summary.doctors} icon={<Stethoscope />} />
                            <SummaryCard label="Dokter Spesialis" value={data.summary.specialists} icon={<Activity />} />
                            <SummaryCard label="Paramedis" value={data.summary.paramedics} icon={<Activity />} />
                            <SummaryCard label="Asisten Dokter" value={data.summary.co_asst} icon={<Users />} />
                            <SummaryCard label="Tenaga Magang" value={data.summary.trainees} icon={<Users />} />
                            <SummaryCard label="Medis Pelanggar" value={data.summary.medics_with_cases} icon={<Activity />} />
                            <SummaryCard label="Total Kasus Komdis" value={data.summary.disciplinary_cases} icon={<Activity />} />
                        </section>}

                        <Card className="gap-0 overflow-hidden py-0">
                            <div className="flex flex-wrap items-center justify-between gap-3 border-b p-4">
                                <div className="flex gap-1 rounded-xl bg-muted p-1">
                                    <Button size="sm" aria-pressed={structure} variant={structure?'default':'ghost'} onClick={()=>setStructure(true)}><Network/>Struktur</Button>
                                    <Button size="sm" aria-pressed={!structure} variant={!structure?'default':'ghost'} onClick={()=>setStructure(false)}><Table2/>Tabel statistik</Button>
                                </div>
                                {!structure && <PageSizeSelect value={perPage} onChange={next => { setPerPage(next); setPage(1); }} />}
                                <div className="flex flex-col gap-2 sm:flex-row">
                                    <label className="relative">
                                        <Search className="text-muted-foreground absolute top-1/2 left-3 size-4 -translate-y-1/2" />
                                        <Input value={search} onChange={(event) => { setSearch(event.target.value); setPage(1); }} placeholder="Cari medis..." className="h-9 w-full pl-9 sm:w-56" />
                                    </label>
                                    <FormSelect aria-label="Filter status medis" value={statusFilter} onValueChange={selectedValue => { setStatusFilter(selectedValue); setPage(1); }} className={nativeSelectClass()}>
                                        <option value="all">Semua status</option>
                                        {[['Active', 'Aktif'], ['On Leave', 'Sedang Cuti'], ['Leave Scheduled', 'Menunggu Cuti'], ['Resigned', 'Resign'], ['Inactive', 'Nonaktif']].map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                                    </FormSelect>
                                </div>
                            </div>

                            {structure ? <Structure key={unit} staff={filteredStaff} unit={unit} select={setSelectedMedic}/> : <>
                            <CardContent className="p-0">
                                <div className="min-w-0">
                                    <Table className="w-full min-w-[1850px] border-collapse text-left text-sm whitespace-nowrap">
                                        <TableHeader className="bg-muted/60 text-muted-foreground">
                                            <TableRow>{columns.map((column) => <TableHead key={column.label} className="px-3 py-2 font-medium"><Button variant="ghost" type="button" onClick={() => column.key && changeSort(column.key)} className="h-auto min-w-0 justify-start whitespace-normal p-0 flex items-center gap-1 whitespace-nowrap text-left">{column.label}{column.key && (sort.key === column.key ? sort.direction === 'asc' ? <ChevronUp className="size-3" /> : <ChevronDown className="size-3" /> : <ArrowUpDown aria-hidden className="size-3 opacity-50" />)}</Button></TableHead>)}</TableRow>
                                        </TableHeader>
                                        <TableBody className="divide-y divide-border">
                                            {visibleStaff.map((member) => (
                                                <TableRow key={member.id} className="hover:bg-muted/50">
                                                    <TableCell className="px-3 py-3"><div className="flex items-center gap-3"><Portrait member={member} unit={unit}/><div><Button variant="link" type="button" onClick={() => setSelectedMedic(member)} className="h-auto w-full min-w-48 justify-start whitespace-normal px-0 py-0 text-left font-medium leading-5 text-foreground hover:text-primary hover:underline">{member.full_name}</Button><p className="text-muted-foreground mt-0.5 text-xs">{member.division || '—'} · {member.role || '—'}</p></div></div></TableCell>
                                                    <TableCell className="px-3 py-3"><div>{member.position_label}</div><div className="text-muted-foreground mt-0.5 text-xs">Masuk: {member.joined_at || '—'}</div></TableCell>
                                                    <TableCell className="px-3 py-3"><StatusBadge status={member.status} /><div className="text-muted-foreground mt-1 text-xs">{member.status_detail}</div></TableCell>
                                                    <TableCell className="px-3 py-3 whitespace-nowrap">{member.tenure}</TableCell>
                                                    <TableCell className="px-3 py-3 whitespace-nowrap">{member.duty_hours}</TableCell>
                                                    <TableCell className="px-3 py-3 text-center">{member.batch && member.batch > 0 ? member.batch : '—'}</TableCell>
                                                    <TableCell className="px-3 py-3 whitespace-nowrap"><strong>{numberFormat.format(member.pharmacy_transactions)}</strong> trx<div className="text-muted-foreground text-xs">${numberFormat.format(member.pharmacy_bonus_60)}</div></TableCell>
                                                    <TableCell className="px-3 py-3 whitespace-nowrap"><strong>{numberFormat.format(member.medical_transactions)}</strong> trx</TableCell>
                                                    <TableCell className="px-3 py-3 text-center">{numberFormat.format(member.assistant_minor)}</TableCell>
                                                    <TableCell className="px-3 py-3 text-center">{numberFormat.format(member.assistant_major)}</TableCell>
                                                    <TableCell className="px-3 py-3 text-center">{numberFormat.format(member.dpjp_minor)}</TableCell>
                                                    <TableCell className="px-3 py-3 text-center">{numberFormat.format(member.dpjp_major)}</TableCell>
                                                    <TableCell className="px-3 py-3"><CertificateBadge present={member.paramedic_class} /></TableCell>
                                                    <TableCell className="px-3 py-3"><CertificateBadge present={member.co_asst_class} /></TableCell>
                                                    <TableCell className="px-3 py-3"><CertificateBadge present={member.heli_certificate} /></TableCell>
                                                    <TableCell className="px-3 py-3 whitespace-nowrap"><strong>{numberFormat.format(member.leave_total)}</strong> pengajuan<div className="text-muted-foreground text-xs">Disetujui {numberFormat.format(member.leave_approved)} | Menunggu {numberFormat.format(member.leave_pending)}</div></TableCell>
                                                </TableRow>
                                            ))}
                                            {visibleStaff.length === 0 && <TableRow><TableCell colSpan={columns.length} className="text-muted-foreground px-4 py-12 text-center">Tidak ada data medis yang cocok.</TableCell></TableRow>}
                                        </TableBody>
                                    </Table>
                                </div>
                            </CardContent>
                            <div className="text-muted-foreground flex flex-col gap-3 border-t px-4 py-3 text-sm sm:flex-row sm:items-center sm:justify-between sm:px-5">
                                <p>Menampilkan {filteredStaff.length === 0 ? 0 : (currentPage - 1) * perPage + 1}–{Math.min(currentPage * perPage, filteredStaff.length)} dari {filteredStaff.length} data</p>
                                <div className="flex items-center gap-2">
                                    <Button variant="outline" size="sm" disabled={currentPage <= 1} onClick={() => setPage((value) => Math.max(1, value - 1))}>Sebelumnya</Button>
                                    <span>Halaman {currentPage} / {pageCount}</span>
                                    <Button variant="outline" size="sm" disabled={currentPage >= pageCount} onClick={() => setPage((value) => Math.min(pageCount, value + 1))}>Berikutnya</Button>
                                </div>
                            </div>
                        </>}
                        </Card>
                    </main>
                    <Dialog open={selectedMedic !== null} onOpenChange={(open) => { if (!open) setSelectedMedic(null); }}>
                        <DialogContent className="flex max-h-[min(92svh,56rem)] max-w-[calc(100vw-1.5rem)] flex-col gap-4 overflow-hidden p-5 sm:max-w-[calc(100vw-3rem)] lg:max-w-[min(94vw,1440px)]">
                            <DialogHeader>
                                <DialogTitle>Profil Petugas</DialogTitle>
                                <DialogDescription className="flex items-center gap-3">{selectedMedic && <Portrait key={selectedMedic.id} member={selectedMedic} unit={unit}/>}{selectedMedic?.full_name}</DialogDescription>
                            </DialogHeader>
                            <div className="min-h-0 overflow-auto">
                                {selectedMedic && <ProfileDetails key={unit + selectedMedic.id} m={selectedMedic} unit={unit}/>}
                                <h3 className="mb-3 font-semibold">Riwayat Rekam Medis</h3>
                                {historyLoading ? (
                                    <p className="text-muted-foreground py-12 text-center">Memuat riwayat rekam medis…</p>
                                ) : historyError ? (
                                    <p className="text-destructive py-12 text-center">{historyError}</p>
                                ) : history.length === 0 ? (
                                    <p className="text-muted-foreground py-12 text-center">Belum ada riwayat rekam medis untuk medis ini.</p>
                                ) : (
                                    <>
                                        <Badge variant="outline" className="mb-3">Total Rekam Medis: {numberFormat.format(history.length)}</Badge>
                                        <Table className="w-full min-w-[900px] border-collapse text-left text-sm whitespace-nowrap">
                                            <TableHeader className="bg-muted/60 text-muted-foreground"><TableRow>{['Tanggal', 'No. Rekam Medis', 'Pasien', 'Peran', 'DPJP', 'Jenis Operasi', 'Nama / Jenis Operasi'].map((label) => <TableHead key={label} className="border-r border-sky-200 px-3 py-2.5 font-semibold last:border-r-0">{label}</TableHead>)}</TableRow></TableHeader>
                                            <TableBody className="divide-y">
                                                {history.map((item) => (
                                                    <TableRow key={item.id} className="hover:bg-muted/50">
                                                        <TableCell className="px-3 py-2.5">{item.created_at || '—'}</TableCell>
                                                        <TableCell className="px-3 py-2.5"><Link href={`/dashboard/medical-records/${item.id}`} className="text-primary hover:underline">{item.record_code}</Link></TableCell>
                                                        <TableCell className="px-3 py-2.5">{item.patient_name}</TableCell>
                                                        <TableCell className="px-3 py-2.5">{item.role}</TableCell>
                                                        <TableCell className="px-3 py-2.5">{item.doctor_name}</TableCell>
                                                        <TableCell className="px-3 py-2.5"><Badge variant="outline" className={item.operation_type === 'Mayor' ? 'border-red-200 bg-red-100 text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200' : 'border-orange-200 bg-orange-100 text-orange-800 dark:border-orange-800 dark:bg-orange-950 dark:text-orange-200'}>{item.operation_type}</Badge></TableCell>
                                                        <TableCell className="px-3 py-2.5">{item.operation_name || '—'}</TableCell>
                                                    </TableRow>
                                                ))}
                                            </TableBody>
                                        </Table>
                                    </>
                                )}
                            </div>
                        </DialogContent>
                    </Dialog>
                </AppShell>
            </TooltipProvider>
        </>
    );
}

const columns: { label: string; key?: keyof RosterMember }[] = [
    { label: 'Nama Medis', key: 'full_name' }, { label: 'Jabatan', key: 'position_label' }, { label: 'Status', key: 'status' },
    { label: 'Lama Bergabung', key: 'tenure' }, { label: 'Jam Bertugas', key: 'duty_hours' }, { label: 'Angkatan', key: 'batch' },
    { label: 'Bonus Farmasi 60%', key: 'pharmacy_bonus_60' }, { label: 'Transaksi Medis', key: 'medical_transactions' },
    { label: 'Asisten Minor', key: 'assistant_minor' }, { label: 'Asisten Mayor', key: 'assistant_major' },
    { label: 'DPJP Minor', key: 'dpjp_minor' }, { label: 'DPJP Mayor', key: 'dpjp_major' },
    { label: 'Kelas Paramedis' }, { label: 'Kelas Asisten Dokter' }, { label: 'Sertifikat Heli' }, { label: 'Total Pengajuan Cuti', key: 'leave_total' },
];

function SummaryCard({ label, value, icon }: { label: string; value: number; icon: ReactNode }) {
    return <Card className="gap-3 py-4"><CardContent className="flex items-center justify-between px-4"><div><p className="text-muted-foreground text-xs font-semibold uppercase tracking-wide">{label}</p><p className="mt-2 text-2xl font-semibold">{numberFormat.format(value)}</p></div><span className="bg-primary/10 text-primary flex size-10 items-center justify-center rounded-2xl">{icon}</span></CardContent></Card>;
}

function StatusBadge({ status }: { status: string }) {
    const colors: Record<string, string> = {
        Active: 'border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400',
        'On Leave': 'border-amber-500/25 bg-amber-500/10 text-amber-700 dark:text-amber-400',
        'Leave Scheduled': 'border-sky-500/25 bg-sky-500/10 text-sky-700 dark:text-sky-400',
        Resigned: 'border-red-500/25 bg-red-500/10 text-red-700 dark:text-red-400',
        Inactive: 'bg-muted text-muted-foreground',
    };
    const label = ({ Active: 'Aktif', 'On Leave': 'Sedang Cuti', 'Leave Scheduled': 'Menunggu Cuti', Resigned: 'Resign', Inactive: 'Nonaktif' } as Record<string, string>)[status] ?? status;
    return <Badge variant="outline" className={colors[status]}>{label}</Badge>;
}

function CertificateBadge({ present }: { present: boolean }) {
    return <Badge variant={present ? 'default' : 'secondary'}>{present ? 'Ada' : 'Belum'}</Badge>;
}
