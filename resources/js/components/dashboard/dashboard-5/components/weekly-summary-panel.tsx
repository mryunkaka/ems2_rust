import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Link, router } from '@inertiajs/react';
import { useState } from 'react';
import { Activity, CalendarRange, FileHeart, Pill } from 'lucide-react';
import { Item, ItemMedia } from '@/components/ui/item';
import { Frame, FramePanel } from '@/components/reui/frame';

import { Card, CardContent } from '@/components/ui/card';
import { Button, buttonVariants } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { ChartPoint, DashboardData } from '../data';
import { PanelHeading } from './panel-heading';

const money = new Intl.NumberFormat('id-ID', { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 });
const date = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'Asia/Jakarta' });

function formatDate(value: string) {
    return date.format(new Date(value + 'T12:00:00Z'));
}

function MetricGroup({ title, metrics, currencyFrom = Infinity }: { title: string; metrics: ChartPoint[]; currencyFrom?: number }) {
    const Icon = title === 'Rekap Farmasi' ? Pill : FileHeart;
    return <Frame className="overflow-hidden">
        <FramePanel className="flex items-center gap-3">
            <Item className="bg-primary/10 text-primary size-9 shrink-0 justify-center rounded-xl border-0 p-0">
                <ItemMedia variant="icon"><Icon className="size-5" aria-hidden="true" /></ItemMedia>
            </Item>
            <div><h2 className="font-semibold">{title}</h2><p className="text-muted-foreground text-xs">Ringkasan periode terpilih</p></div>
        </FramePanel>
        <FramePanel>
            <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2 @5xl:grid-cols-4">
                {metrics.map((metric, index) => <div key={metric.label} className="border-border bg-muted/30 min-w-0 space-y-2 rounded-xl border p-3">
                    <p className="text-muted-foreground text-sm">{metric.label}</p>
                    <p className="text-xl font-semibold tabular-nums">{index >= currencyFrom ? money.format(metric.value) : metric.value.toLocaleString('id-ID')}</p>
                </div>)}
            </div>
        </FramePanel>
    </Frame>;
}

export function WeeklySummaryPanel({ dashboard }: { dashboard: DashboardData }) {
    const { weekly, weekly_unit, can_choose_unit } = dashboard;
    const [range, setRange] = useState(weekly.range);
    const [from, setFrom] = useState(weekly.start);
    const [to, setTo] = useState(weekly.end);
    const ranges = { today: 'Hari Ini', yesterday: 'Kemarin', last7: '7 Hari Terakhir',
        week1: '3 Minggu Lalu', week2: '2 Minggu Lalu', week3: 'Minggu Lalu', week4: 'Minggu Ini',
        month1: 'Bulan Ini', custom: 'Rentang Custom' };
    const maxIncome = Math.max(1, ...weekly.weeks.map(week => week.income));
    return <section className="space-y-5">
        <header className="flex flex-wrap items-start justify-between gap-3">
            <div className="flex min-w-0 items-center gap-3">
                <Item className="bg-primary text-primary-foreground size-12 shrink-0 justify-center rounded-2xl border-0 p-0 shadow-sm">
                    <ItemMedia variant="icon"><Activity className="size-6" aria-hidden="true" /></ItemMedia>
                </Item>
                <div>
                    <p className="text-primary dark:text-foreground text-xs font-semibold tracking-wide">{weekly_unit === 'alta' ? 'ALTA EMS' : 'ROXWOOD EMS'}</p>
                    <h1 className="text-2xl font-semibold tracking-tight">Dashboard</h1>
                    <p className="text-muted-foreground flex flex-wrap items-center gap-1.5 text-sm"><CalendarRange className="size-4" aria-hidden="true" />{weekly_unit === 'alta' ? 'Alta' : 'Roxwood'} · {formatDate(weekly.start)} – {formatDate(weekly.end)}</p>
                </div>
            </div>
            {can_choose_unit && <nav aria-label="Unit dashboard" className="flex gap-2">
                {['roxwood', 'alta'].map(unit => <Link key={unit} href={'/dashboard?'+new URLSearchParams({
                    unit, range: weekly.range, ...(weekly.range === 'custom' ? { from: weekly.start, to: weekly.end } : {})
                }).toString()}
                    className={buttonVariants({ variant: weekly_unit === unit ? 'default' : 'outline', size: 'sm' })}>
                    {unit === 'alta' ? 'Alta' : 'Roxwood'}
                </Link>)}
            </nav>}
        </header>
        <Card><CardContent>
            <form className="flex flex-wrap items-end gap-3" onSubmit={e => {
                e.preventDefault();
                router.get('/dashboard', { unit: weekly_unit, range, ...(range === 'custom' ? { from, to } : {}) });
            }}>
                <label className="grid gap-1 text-sm">Rentang
                    <Select value={range} onValueChange={value => { if (value) setRange(value); }}>
                        <SelectTrigger className="w-full" aria-label="Rentang"><SelectValue /></SelectTrigger>
                        <SelectContent>
                            {Object.entries(ranges).map(([value, label]) => <SelectItem key={value} value={value}>{label}</SelectItem>)}
                        </SelectContent>
                    </Select>
                </label>
                {range === 'custom' && <>
                    <label className="grid gap-1 text-sm">Tanggal Awal<Input type="date" required value={from} onChange={e => setFrom(e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Tanggal Akhir<Input type="date" required min={from} value={to} onChange={e => setTo(e.target.value)} /></label>
                </>}
                <Button type="submit">Terapkan</Button>
            </form>
        </CardContent></Card>
        <MetricGroup title="Rekap Farmasi" metrics={weekly.pharmacy} currencyFrom={9} />
        <MetricGroup title="Rekap Medis" metrics={weekly.medical} />
        {dashboard.pharmacy_winners && <section className="space-y-3" aria-label="Pharmacy Bonus Leaders">
            <h2 className="text-lg font-semibold">Pharmacy Bonus Leaders</h2>
            <div className="grid gap-3 @md:grid-cols-3">
                {dashboard.pharmacy_winners.map(winner => <Card key={winner.label}>
                    <CardContent className="space-y-1 p-4">
                        <p className="text-muted-foreground text-sm">{winner.label}</p>
                        <p className="break-words font-semibold">{winner.medic ?? '—'}</p>
                        <p className="text-muted-foreground text-sm tabular-nums">{money.format(winner.bonus)}</p>
                    </CardContent>
                </Card>)}
            </div>
        </section>}
        <div className="grid gap-4 @5xl:grid-cols-2">
            <Card><CardContent className="space-y-4 p-4">
                <PanelHeading title="Penjualan Mingguan (Perusahaan)" description="Total pemasukan empat minggu terakhir" />
                {weekly.weeks.map(week => <div key={week.start} className="space-y-1">
                    <div className="flex flex-wrap justify-between gap-2 text-sm">
                        <span>{formatDate(week.start)} – {formatDate(week.end)}</span>
                        <span className="font-medium tabular-nums">{money.format(week.income)}</span>
                    </div>
                    <div className="bg-muted h-2 overflow-hidden rounded-full">
                        <div className="bg-primary h-full rounded-full" style={{ width: (week.income / maxIncome * 100)+'%' }} />
                    </div>
                </div>)}
            </CardContent></Card>
            <Card><CardContent className="space-y-4 p-4">
                <PanelHeading title="Juara Mingguan (Medis)" description="Bonus farmasi tertinggi per minggu" />
                {weekly.weeks.map(week => <div key={week.start} className="border-b pb-3 last:border-0">
                    <p className="text-muted-foreground text-xs">{formatDate(week.start)} – {formatDate(week.end)}</p>
                    <p className="font-medium">{week.winner || '—'}</p>
                    <p className="text-muted-foreground text-sm">{money.format(week.bonus)}</p>
                </div>)}
            </CardContent></Card>
        </div>
    </section>;
}
