import { FormSelect } from '@/components/form-select';
import { PageSizeSelect } from '@/components/table-pagination';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell, TableFooter } from '@/components/ui/table';
import { Head } from '@inertiajs/react';
import { ArrowDownUp, Award, Bandage, CalendarDays, ChevronLeft, ChevronRight, Pill, Search, Syringe } from 'lucide-react';
import { useState, type ReactNode } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type RankingRow = {
    rank: number;
    medic_name: string;
    position: string;
    transaction_count: number;
    bandage_count: number;
    ifaks_count: number;
    painkiller_count: number;
    item_count: number;
    total_price: number;
    bonus: number;
};

type RankingTotals = Omit<RankingRow, 'rank' | 'medic_name' | 'position'>;

type Props = {
    rows: RankingRow[];
    totals: RankingTotals;
    range: string;
    start: string;
    end: string;
    period_start: string;
    period_end: string;
    unit: string;
    can_choose_unit: boolean;
};

const columns: { key: keyof RankingRow; label: string }[] = [
    { key: 'rank', label: '#' },
    { key: 'medic_name', label: 'Nama Medis' },
    { key: 'position', label: 'Jabatan' },
    { key: 'transaction_count', label: 'Total Transaksi' },
    { key: 'bandage_count', label: 'Total Bandage' },
    { key: 'ifaks_count', label: 'Total IFAKS' },
    { key: 'painkiller_count', label: 'Total Painkiller' },
    { key: 'item_count', label: 'Total Item' },
    { key: 'total_price', label: 'Total Harga' },
    { key: 'bonus', label: 'Bonus (40%)' },
];

const countFormat = new Intl.NumberFormat('id-ID');
const moneyFormat = new Intl.NumberFormat('en-US');
const dateFormat = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', year: 'numeric' });

function formatDate(value: string) {
    return dateFormat.format(new Date(`${value}T00:00:00`));
}

function money(value: number) {
    return `$${moneyFormat.format(value)}`;
}

export default function MedicalRankingPage(props: Props) {
    const [range, setRange] = useState(props.range);
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(1);
    const [pageSize, setPageSize] = useState(10);
    const [sort, setSort] = useState<{ key: keyof RankingRow; direction: 1 | -1 }>({ key: 'total_price', direction: -1 });
    const filtered = props.rows.filter(row => columns.some(({ key }) =>
        String(row[key]).toLowerCase().includes(search.trim().toLowerCase()),
    )).sort((a, b) => {
        const left = a[sort.key];
        const right = b[sort.key];
        return sort.direction * (typeof left === 'number' && typeof right === 'number'
            ? left - right
            : String(left).localeCompare(String(right), 'id', { numeric: true }));
    });
    const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
    const currentPage = Math.min(page, pages);
    const visible = filtered.slice((currentPage - 1) * pageSize, currentPage * pageSize);
    const filteredTotals = filtered.reduce((total, row) => ({
        transaction_count: total.transaction_count + row.transaction_count,
        bandage_count: total.bandage_count + row.bandage_count,
        ifaks_count: total.ifaks_count + row.ifaks_count,
        painkiller_count: total.painkiller_count + row.painkiller_count,
        item_count: total.item_count + row.item_count,
        total_price: total.total_price + row.total_price,
        bonus: total.bonus + row.bonus,
    }), { transaction_count: 0, bandage_count: 0, ifaks_count: 0, painkiller_count: 0, item_count: 0, total_price: 0, bonus: 0 });

    function sortBy(key: keyof RankingRow) {
        setSort(previous => ({ key, direction: previous.key === key && previous.direction === 1 ? -1 : 1 }));
        setPage(1);
    }

    function unitUrl(unit: string) {
        const params = new URLSearchParams({ unit, range: props.range });
        if (props.range === 'custom') {
            params.set('start', props.start);
            params.set('end', props.end);
        }
        return '/dashboard/medical-ranking?' + params.toString();
    }

    return (
        <>
            <Head title="Medical Ranking" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <section className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm">
                            <Award className="size-4" /> {props.unit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'}
                        </p>
                        <h1 className="text-2xl font-semibold tracking-tight">Medical Ranking</h1>
                        <p className="text-muted-foreground text-sm">
                            Pharmacy staff ranking by transaction value · {formatDate(props.period_start)} –{' '}
                            {formatDate(props.period_end)}
                        </p>
                    </section>
                    {props.can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                        {['roxwood', 'alta'].map(unit => <a key={unit} href={unitUrl(unit)}
                            aria-current={props.unit === unit ? 'page' : undefined}
                            className={props.unit === unit ? 'bg-primary text-primary-foreground rounded-full px-4 py-2 text-sm' : 'border-border rounded-full border px-4 py-2 text-sm'}>
                            {unit === 'alta' ? 'Alta' : 'Roxwood'}
                        </a>)}
                    </nav>}

                    <Card>
                        <CardContent className="space-y-5 pt-6">
                            <h2 className="font-semibold">Filter Date Range</h2>
                            <div className="grid gap-3 sm:grid-cols-3">
                                <MetricCard label="Total Bandage" value={props.totals.bandage_count} icon={<Bandage />} />
                                <MetricCard label="Total IFAKS" value={props.totals.ifaks_count} icon={<Syringe />} />
                                <MetricCard label="Total Painkiller" value={props.totals.painkiller_count} icon={<Pill />} />
                            </div>
                            <form method="get" action="/dashboard/medical-ranking" className="grid gap-3 sm:grid-cols-2 xl:grid-cols-[minmax(12rem,1fr)_minmax(12rem,1fr)_minmax(12rem,1fr)_auto] xl:items-end">
                                <input type="hidden" name="unit" value={props.unit} />
                                <label className="grid gap-1.5 text-sm font-medium">
                                    Range
                                    <FormSelect
                                        name="range"
                                        value={range}
                                        onValueChange={selectedValue => setRange(selectedValue)}
                                        className={nativeSelectClass()}
                                    >
                                        <option value="current_week">This Week</option>
                                        <option value="last_week">Previous Week</option>
                                        <option value="custom">Custom</option>
                                    </FormSelect>
                                </label>
                                {range === 'custom' && (
                                    <>
                                        <label className="grid gap-1.5 text-sm font-medium">
                                            Start Date
                                            <Input type="date" name="start" defaultValue={props.start || props.period_start} required />
                                        </label>
                                        <label className="grid gap-1.5 text-sm font-medium">
                                            End Date
                                            <Input type="date" name="end" defaultValue={props.end || props.period_end} required />
                                        </label>
                                    </>
                                )}
                                <Button type="submit" variant="outline" className="sm:col-span-2 xl:col-span-1">
                                    <CalendarDays className="size-4" /> Apply
                                </Button>
                            </form>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardContent className="p-0">
                            <h2 className="px-6 pt-6 font-semibold">Medical Ranking by Total Value</h2>
                            <div className="flex flex-wrap items-center justify-between gap-3 px-6 py-4">
                                <label className="flex items-center gap-2 text-sm">
                                    Show
                                    <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(1); }} />
                                    entries
                                </label>
                                <label className="flex items-center gap-2 text-sm">
                                    <Search className="size-4 text-muted-foreground" />
                                    <Input aria-label="Search ranking" placeholder="Search..." value={search}
                                        onChange={event => { setSearch(event.target.value); setPage(1); }} />
                                </label>
                            </div>
                            <div className="min-w-0">
                                <Table className="w-full min-w-[1050px] border-collapse text-sm">
                                    <TableHeader className="bg-muted text-left text-muted-foreground dark:bg-muted dark:text-slate-300">
                                        <TableRow>
                                            {columns.map(({ key, label }) => (
                                                <TableHead key={key} aria-sort={sort.key === key ? (sort.direction === 1 ? 'ascending' : 'descending') : 'none'} className="whitespace-nowrap border-b px-3 py-3 font-semibold">
                                                    <Button variant="ghost" type="button" onClick={() => sortBy(key)} className="h-auto min-w-0 justify-start whitespace-normal p-0 inline-flex items-center gap-1">
                                                        {label} <ArrowDownUp className="size-3" />
                                                    </Button>
                                                </TableHead>
                                            ))}
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {visible.map((row) => (
                                            <TableRow key={row.rank} className="border-b last:border-0 hover:bg-muted/40">
                                                <TableCell className="px-3 py-3">{row.rank}</TableCell>
                                                <TableCell className="whitespace-nowrap px-3 py-3 font-medium">{row.medic_name}</TableCell>
                                                <TableCell className="whitespace-nowrap px-3 py-3">{row.position}</TableCell>
                                                <TableCell className="px-3 py-3">{countFormat.format(row.transaction_count)}</TableCell>
                                                <TableCell className="px-3 py-3">{countFormat.format(row.bandage_count)}</TableCell>
                                                <TableCell className="px-3 py-3">{countFormat.format(row.ifaks_count)}</TableCell>
                                                <TableCell className="px-3 py-3">{countFormat.format(row.painkiller_count)}</TableCell>
                                                <TableCell className="px-3 py-3">{countFormat.format(row.item_count)}</TableCell>
                                                <TableCell className="whitespace-nowrap px-3 py-3">{money(row.total_price)}</TableCell>
                                                <TableCell className="whitespace-nowrap px-3 py-3">{money(row.bonus)}</TableCell>
                                            </TableRow>
                                        ))}
                                        {visible.length === 0 && (
                                            <TableRow><TableCell colSpan={10} className="text-muted-foreground px-4 py-12 text-center">Belum ada transaksi pada rentang tanggal ini.</TableCell></TableRow>
                                        )}
                                    </TableBody>
                                    <TableFooter className="bg-muted/40 font-semibold">
                                        <TableRow>
                                            <TableCell colSpan={3} className="whitespace-nowrap px-3 py-3 text-right">TOTAL</TableCell>
                                            <TableCell className="px-3 py-3">{countFormat.format(filteredTotals.transaction_count)}</TableCell>
                                            <TableCell className="px-3 py-3">{countFormat.format(filteredTotals.bandage_count)}</TableCell>
                                            <TableCell className="px-3 py-3">{countFormat.format(filteredTotals.ifaks_count)}</TableCell>
                                            <TableCell className="px-3 py-3">{countFormat.format(filteredTotals.painkiller_count)}</TableCell>
                                            <TableCell className="px-3 py-3">{countFormat.format(filteredTotals.item_count)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{money(filteredTotals.total_price)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{money(filteredTotals.bonus)}</TableCell>
                                        </TableRow>
                                    </TableFooter>
                                </Table>
                            </div>
                            <div className="flex flex-wrap items-center justify-between gap-3 px-6 py-4 text-sm">
                                <p className="text-muted-foreground">
                                    {filtered.length === 0 ? 0 : (currentPage - 1) * pageSize + 1}–{Math.min(currentPage * pageSize, filtered.length)} of {filtered.length} entries
                                </p>
                                <nav aria-label="Ranking pagination" className="flex items-center gap-2">
                                    <Button type="button" variant="outline" disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)}><ChevronLeft className="size-4" /> Previous</Button>
                                    <span>{currentPage} / {pages}</span>
                                    <Button type="button" variant="outline" disabled={currentPage >= pages} onClick={() => setPage(currentPage + 1)}>Next <ChevronRight className="size-4" /></Button>
                                </nav>
                            </div>
                        </CardContent>
                    </Card>
                </main>
            </AppShell>
        </>
    );
}

function MetricCard({ label, value, icon }: { label: string; value: number; icon: ReactNode }) {
    return (
        <div className="bg-muted/40 flex items-center justify-between rounded-xl border p-4">
            <div>
                <p className="text-muted-foreground text-sm">{label}</p>
                <p className="mt-1 text-2xl font-semibold">{countFormat.format(value)}</p>
            </div>
            <span className="bg-primary/10 text-primary flex size-10 items-center justify-center rounded-xl [&_svg]:size-5">{icon}</span>
        </div>
    );
}
