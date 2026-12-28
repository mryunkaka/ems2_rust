import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Link, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { CalendarRange, FileHeart, Pill } from 'lucide-react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Item, ItemMedia } from '@/components/ui/item';
import { Frame, FramePanel } from '@/components/reui/frame';

import { Card, CardContent } from '@/components/ui/card';
import { Button, buttonVariants } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { formatDate, type ChartPoint, type DashboardData } from '../data';
import { PanelHeading } from './panel-heading';
import { MedicIdentity } from './medic-identity';

const money = new Intl.NumberFormat('id-ID', { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 });

function MetricGroup({ title, metrics, currencyFrom = Infinity }: { title: string; metrics: ChartPoint[]; currencyFrom?: number }) {
    const Icon = title === 'Rekap Farmasi' ? Pill : FileHeart;
    return <Frame className="overflow-hidden">
        <FramePanel className="flex items-center gap-3">
            <Item className="bg-primary/10 text-primary size-9 shrink-0 justify-center rounded-xl border-0 p-0">
                <ItemMedia variant="icon"><Icon className="size-5" aria-hidden="true" /></ItemMedia>
            </Item>
            <h2 className="font-semibold">{title}</h2>
        </FramePanel>
        <FramePanel>
            <div className="grid grid-cols-2 gap-x-4 gap-y-5 @2xl:grid-cols-4">
                {metrics.map((metric, index) => <div key={metric.label} className={index >= currencyFrom ? 'bg-muted/60 col-span-2 rounded-lg p-3 @3xl:col-span-1' : 'min-w-0'}>
                    <p className="text-muted-foreground text-xs leading-5">{metric.label}</p>
                    <p className="mt-1 text-lg font-semibold tabular-nums [overflow-wrap:anywhere]">{index >= currencyFrom ? money.format(metric.value) : metric.value.toLocaleString('id-ID')}</p>
                </div>)}
            </div>
        </FramePanel>
    </Frame>;
}

export function WeeklySummaryPanel({ dashboard }: { dashboard: DashboardData }) {
    const { weekly, weekly_unit, can_choose_unit } = dashboard;
    const { current_account: account } = usePage<{ current_account?: { photo_url?: string | null; role: string } }>().props;
    const initials = dashboard.full_name.trim().split(/\s+/).slice(0, 2).map(part => part[0]).join('').toUpperCase();
    const [range, setRange] = useState(weekly.range);
    const [from, setFrom] = useState(weekly.start);
    const [to, setTo] = useState(weekly.end);
    const ranges = { today: 'Hari Ini', yesterday: 'Kemarin', last7: '7 Hari Terakhir',
        week1: '3 Minggu Lalu', week2: '2 Minggu Lalu', week3: 'Minggu Lalu', week4: 'Minggu Ini',
        month1: 'Bulan Ini', custom: 'Rentang Custom' };
    const maxIncome = Math.max(1, ...weekly.weeks.map(week => week.income));
    return <section className="space-y-5">
        <Frame>
        <FramePanel className="flex flex-wrap items-center justify-between gap-4">
            <div className="flex min-w-0 items-center gap-3">
                <Link href="/dashboard/account-settings" aria-label="Pengaturan akun" className="rounded-full focus-visible:ring-2">
                    <Avatar className="size-14 @md:size-16">
                        <AvatarImage className="object-cover" src={account?.photo_url || undefined} alt="" />
                        <AvatarFallback className="bg-primary/10 text-primary font-semibold">{initials}</AvatarFallback>
                    </Avatar>
                </Link>
                <div className="min-w-0">
                    <h1 className="text-muted-foreground text-sm">Dashboard {weekly_unit === 'alta' ? 'Alta' : 'Roxwood'} EMS</h1>
                    <p className="text-xl font-semibold tracking-tight [overflow-wrap:anywhere] @md:text-2xl">{dashboard.full_name}</p>
                    <p className="text-muted-foreground text-sm">{account?.role}</p>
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
        </FramePanel>
        <FramePanel className="flex flex-wrap items-center justify-between gap-3">
            <p className="flex items-center gap-2 text-sm font-medium"><CalendarRange className="size-4" aria-hidden="true" />{formatDate(weekly.start)} – {formatDate(weekly.end)}</p>
            <form className="flex flex-wrap items-end gap-3" onSubmit={e => {
                e.preventDefault();
                router.get('/dashboard', { unit: weekly_unit, range, ...(range === 'custom' ? { from, to } : {}) });
            }}>
                <label className="grid gap-1 text-sm">Rentang
                    <Select items={ranges} value={range} onValueChange={value => { if (value) setRange(value); }}>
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
        </FramePanel>
        </Frame>
        <MetricGroup title="Rekap Farmasi" metrics={weekly.pharmacy} currencyFrom={9} />
        <MetricGroup title="Rekap Medis" metrics={weekly.medical} />
        {dashboard.pharmacy_winners && <section className="space-y-3" aria-label="Bonus farmasi tertinggi">
            <h2 className="text-lg font-semibold">Bonus farmasi tertinggi</h2>
            <div className="grid gap-3 @md:grid-cols-3">
                {dashboard.pharmacy_winners.map(winner => <Card key={winner.label}>
                    <CardContent className="space-y-1 p-4">
                        <p className="text-muted-foreground text-sm">{winner.label}</p>
                        <MedicIdentity name={winner.medic} photo={winner.photo_url} detail={money.format(winner.bonus)} />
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
                    <MedicIdentity name={week.winner} photo={week.photo_url} detail={money.format(week.bonus)} />
                </div>)}
            </CardContent></Card>
        </div>
    </section>;
}
