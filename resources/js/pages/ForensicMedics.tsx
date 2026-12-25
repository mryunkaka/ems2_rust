import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { buttonVariants } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

type Medic = {
    id: number; name: string; position: string; batch: number | null; status: string; status_detail: string;
    promotion: string | null; tenure: number; plastic: boolean; minor: boolean; major: boolean;
    visum: boolean; visum_link: boolean; class: string; certificates: string; certificate_detail: string;
};

const positions: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Asst',
    general_practitioner: 'Dokter Umum', specialist: 'Dokter Spesialis',
};

function dateLabel(value: string | null) {
    if (!value) return '—';
    const date = new Date(value + 'T12:00:00');
    return Number.isNaN(date.getTime()) ? '—' : new Intl.DateTimeFormat('id-ID', {
        day: 'numeric', month: 'long', year: 'numeric',
    }).format(date);
}

function DocumentBadge({ present }: { present: boolean }) {
    return <Badge variant="secondary" className={present ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300' : ''}>
        {present ? 'Completed' : 'Not Yet'}
    </Badge>;
}

export default function ForensicMedics({ medics, unit, can_choose_unit, position: initialPosition }: {
    medics: Medic[]; unit: string; can_choose_unit: boolean; position: string;
}) {
    const [search, setSearch] = useState('');
    const [position, setPosition] = useState(initialPosition || 'all');
    const filtered = medics.filter(m => position === 'all' || m.position === position);
    const visible = filtered.filter(m => (m.name + ' ' + (positions[m.position] || m.position)).toLowerCase().includes(search.toLowerCase()));
    const stats = [
        ['Total Medis', filtered.length],
        ['Available', filtered.filter(m => m.status === 'Available').length],
        ['Cuti', filtered.filter(m => ['On Leave', 'Scheduled Leave'].includes(m.status)).length],
        ['Sertifikat Lengkap', filtered.filter(m => m.certificates === 'Lengkap').length],
    ];
    return <><Head title="Forensic Medical Staff" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Forensic Medical Staff</h1>
            <p className="text-muted-foreground text-sm">Daftar medis divisi forensik dan sertifikasi.</p></header>
        {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
            {['roxwood', 'alta'].map(option => <Link key={option} href={'/dashboard/forensic-medics?unit=' + option}
                className={buttonVariants({ variant: unit === option ? 'default' : 'outline' })}>{option === 'alta' ? 'Alta' : 'Roxwood'}</Link>)}
        </nav>}
        <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
            {stats.map(([label, count]) => <Card key={label}><CardContent>
                <p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{count}</p>
            </CardContent></Card>)}
        </div>
        <Card><CardContent className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <Input className="max-w-sm" placeholder="Cari nama atau jabatan..." value={search} onChange={e => setSearch(e.target.value)} />
                <Select value={position} onValueChange={value => setPosition(value ?? 'all')}>
                    <SelectTrigger><SelectValue /></SelectTrigger>
                    <SelectContent><SelectItem value="all">Semua jabatan</SelectItem>
                        {Object.entries(positions).map(([value, label]) => <SelectItem key={value} value={value}>{label}</SelectItem>)}
                    </SelectContent>
                </Select>
                <a className={buttonVariants({ variant: 'outline' })} href={'/dashboard/forensic-medics/export?' + new URLSearchParams({
                    unit, ...(position === 'all' ? {} : { position }),
                })} download>Export Excel</a>
            </div>
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['No', 'Name', 'Position', 'Status', 'Promotion Date', 'Tenure (Days)', 'Plastic Surgery', 'Minor Surgery',
                    'Major Surgery', 'Sertifikasi Visum', 'Medical Class', 'Certificate Status'].map(h =>
                    <TableHead key={h} className="border-border whitespace-nowrap border-b p-2">{h}</TableHead>)}</TableRow></TableHeader>
                <TableBody>{visible.map((m, i) => <TableRow key={m.id} className="border-border border-b">
                    <TableCell className="p-2">{i + 1}</TableCell>
                    <TableCell className="whitespace-nowrap p-2"><strong>{m.name}</strong>
                        <p className="text-muted-foreground text-xs">{m.batch && m.batch > 0 ? 'Batch ' + m.batch : 'Tanpa Batch'}</p></TableCell>
                    <TableCell className="whitespace-nowrap p-2">{positions[m.position] || m.position}</TableCell>
                    <TableCell className="whitespace-nowrap p-2"><Badge variant="secondary" className={
                        m.status === 'Available' ? 'bg-emerald-100 text-emerald-800' :
                        m.status === 'On Leave' || m.status === 'Scheduled Leave' ? 'bg-orange-100 text-orange-800' :
                        m.status === 'Resigned' ? 'bg-red-100 text-red-800' : ''}>{m.status}</Badge>
                        <p className="text-muted-foreground text-xs">{m.status_detail}</p></TableCell>
                    <TableCell className="whitespace-nowrap p-2">{dateLabel(m.promotion)}</TableCell><TableCell className="p-2">{m.tenure.toLocaleString('id-ID')}</TableCell>
                    <TableCell className="p-2"><DocumentBadge present={m.plastic} /></TableCell>
                    <TableCell className="p-2"><DocumentBadge present={m.minor} /></TableCell>
                    <TableCell className="p-2"><DocumentBadge present={m.major} /></TableCell>
                    <TableCell className="p-2">{m.visum_link ? <a className="text-primary underline" target="_blank" rel="noopener noreferrer"
                        href={'/dashboard/forensic-medics/' + m.id + '/visum?' + new URLSearchParams({ unit })}>Bersertifikat</a> : m.visum ? 'Bersertifikat · Berkas belum tersedia' : 'Belum Bersertifikat'}</TableCell>
                    <TableCell className="p-2">{m.class}</TableCell>
                    <TableCell className="p-2"><Badge variant="secondary" className={m.certificates === 'Lengkap'
                        ? 'bg-emerald-100 text-emerald-800' : 'bg-orange-100 text-orange-800'}>{m.certificates}</Badge>
                        <p className="text-muted-foreground text-xs">{m.certificate_detail}</p></TableCell>
                </TableRow>)}</TableBody></Table></div>
            {!visible.length && <p className="text-muted-foreground text-sm">Tidak ada data.</p>}
        </CardContent></Card>
    </main></AppShell></>;
}
