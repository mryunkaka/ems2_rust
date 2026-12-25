import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { PageSizeSelect } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type OnlineUser = { id: number; name: string; role: string; position: string; division: string; batch: number | null; seconds: number };
type ActiveGroup = { id: number; batch: number; code: string; name: string; role: string };
type Props = { online: OnlineUser[]; groups: ActiveGroup[]; is_online: boolean; user_name: string; unit: string; can_switch: boolean };

function OnlineDuration({ seconds }: { seconds: number }) {
    const [elapsed, setElapsed] = useState(0);
    useEffect(() => {
        const start = Date.now();
        setElapsed(0);
        const timer = window.setInterval(() => setElapsed(Math.floor((Date.now() - start) / 1000)), 1000);
        return () => window.clearInterval(timer);
    }, [seconds]);
    const total = seconds + elapsed;
    return <>{Math.floor(total / 3600)}j {Math.floor(total % 3600 / 60)}m {total % 60}d</>;
}

export default function UserAvailability({ online, groups, is_online, user_name, unit, can_switch }: Props) {
    const { status } = usePage<{ status?: string }>().props;
    useEffect(() => {
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') router.reload({ only: ['online', 'groups', 'is_online'] });
        }, 30000);
        return () => window.clearInterval(timer);
    }, []);
    return <><Head title="User Availability" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">User Availability</h1>
            <p className="text-muted-foreground text-sm">Status online untuk menentukan ketersediaan anggota kelompok aktif.</p></header>
        {can_switch && <div className="flex gap-2">{['roxwood','alta'].map(value =>
            <Link key={value} className={buttonVariants({variant:unit === value ? 'default' : 'outline'})}
                href={'/dashboard/user-availability?unit=' + value}>{value === 'roxwood' ? 'Roxwood' : 'Alta'}</Link>)}</div>}
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-3">
            <h2 className="font-semibold">Status Saya</h2>
            <div className="flex flex-wrap items-center gap-3">
                <div className="grow"><p className="font-medium">{user_name}</p>
                    <Badge variant={is_online ? 'default' : 'secondary'}>{is_online ? 'Online' : 'Belum Tersedia'}</Badge></div>
                <Button variant="outline" onClick={() => router.post('/dashboard/training-groups/presence', {
                    status: is_online ? 'offline' : 'online', return_to: 'availability', unit
                })}>{is_online ? 'Set Offline' : 'Set Online'}</Button>
            </div>
            <h3 className="font-medium">Grup Aktif Saya</h3>
            {groups.length ? groups.map(g => <div key={g.id} className="bg-muted/40 space-y-1 rounded-xl border p-3 text-sm">
                <p className="font-medium">{g.name}</p>
                <p className="text-muted-foreground">{g.code} · Batch {g.batch} · {g.role}</p>
            </div>) : <p className="text-muted-foreground text-sm">Belum ada penempatan grup aktif.</p>}
        </CardContent></Card>
        <OnlineUsersTable online={online} />
    </main></AppShell></>;
}

const columns = [
    { key: 'name', label: 'Nama' }, { key: 'role', label: 'Role' },
    { key: 'position', label: 'Jabatan' }, { key: 'batch', label: 'Batch' },
    { key: 'seconds', label: 'Durasi Online' },
] as const;
type SortColumn = typeof columns[number]['key'];

function OnlineUsersTable({ online }: { online: OnlineUser[] }) {
    const [search, setSearch] = useState('');
    const [sort, setSort] = useState<SortColumn>('name');
    const [ascending, setAscending] = useState(true);
    const [page, setPage] = useState(1);
    const [pageSize, setPageSize] = useState(10);
    const term = search.trim().toLocaleLowerCase('id');
    const filtered = online.filter(user => [user.name, user.division, user.role, user.position, user.batch ?? '']
        .some(value => String(value).toLocaleLowerCase('id').includes(term)));
    filtered.sort((a, b) => {
        const first = a[sort] ?? '';
        const second = b[sort] ?? '';
        const comparison = typeof first === 'number' && typeof second === 'number'
            ? first - second : String(first).localeCompare(String(second), 'id', { numeric: true });
        return (ascending ? comparison : -comparison) || a.id - b.id;
    });
    const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
    const currentPage = Math.min(page, pages);
    const start = (currentPage - 1) * pageSize;

    function sortBy(key: SortColumn) {
        setAscending(key === sort ? !ascending : true);
        setSort(key);
        setPage(1);
    }

    return <Card><CardContent className="space-y-4">
        <h2 className="font-semibold">User RH Yang Sedang Online</h2>
        <div className="flex flex-wrap items-center justify-between gap-3">
            <label className="flex items-center gap-2 text-sm">Tampilkan
                <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(1); }} />
            </label>
            <Input className="w-full sm:w-64" aria-label="Cari user online" placeholder="Cari nama, divisi, atau jabatan..."
                value={search} onChange={event => { setSearch(event.target.value); setPage(1); }} />
        </div>
        <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm">
            <TableHeader className="text-muted-foreground bg-muted/40"><TableRow>{columns.map(column =>
                <TableHead key={column.key} className="whitespace-nowrap p-3" aria-sort={sort === column.key ? ascending ? 'ascending' : 'descending' : 'none'}>
                    <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 inline-flex items-center gap-1" onClick={() => sortBy(column.key)}>
                        {column.label}<span aria-hidden="true">{sort === column.key ? ascending ? <SortArrowUp aria-hidden className="size-3.5 opacity-70" /> : <SortArrowDown aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span>
                    </Button>
                </TableHead>)}</TableRow></TableHeader>
            <TableBody>{filtered.slice(start, start + pageSize).map(user => <TableRow key={user.id} className="border-border border-t">
                <TableCell className="whitespace-nowrap p-3"><div className="font-medium">{user.name}</div><div className="text-muted-foreground text-xs">{user.division || '—'}</div></TableCell>
                <TableCell className="whitespace-nowrap p-3">{user.role}</TableCell><TableCell className="whitespace-nowrap p-3">{user.position}</TableCell>
                <TableCell className="p-3">{user.batch || '—'}</TableCell><TableCell className="whitespace-nowrap p-3"><OnlineDuration seconds={user.seconds} /></TableCell>
            </TableRow>)}{!filtered.length && <TableRow><TableCell colSpan={5} className="text-muted-foreground p-6 text-center">
                {term ? 'Tidak ada pengguna yang cocok.' : 'Belum ada pengguna online.'}
            </TableCell></TableRow>}</TableBody>
        </Table></div>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
            <span className="text-muted-foreground">{filtered.length ? start + 1 : 0}–{Math.min(start + pageSize, filtered.length)} dari {filtered.length} data</span>
            <div className="flex items-center gap-2">
                <Button type="button" variant="outline" size="sm" disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)}>Sebelumnya</Button>
                <span>{currentPage} / {pages}</span>
                <Button type="button" variant="outline" size="sm" disabled={currentPage >= pages} onClick={() => setPage(currentPage + 1)}>Berikutnya</Button>
            </div>
        </div>
    </CardContent></Card>;
}
