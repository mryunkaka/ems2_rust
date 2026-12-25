import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, router } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Totals = { medics: number; transactions: number; items: number; revenue: number; bonus: number };
type Props = { totals: Totals; range: string; start: string; finish: string; unit: string; can_choose_unit: boolean };
const ranges = [
    ['today', 'Hari ini'], ['yesterday', 'Kemarin'], ['last7', '7 hari terakhir'],
    ['week1', '3 minggu lalu'], ['week2', '2 minggu lalu'], ['week3', 'Minggu lalu'],
    ['week4', 'Minggu ini'], ['month1', 'Bulan ini'], ['custom', 'Tanggal khusus'],
];
const money = (value: number) => '$' + new Intl.NumberFormat('en-US').format(value);

export default function PayrollSummary({ totals, range, start, finish, unit, can_choose_unit }: Props) {
    const [selected, setSelected] = useState(range);
    const [from, setFrom] = useState(start);
    const [to, setTo] = useState(finish);
    const [selectedUnit, setSelectedUnit] = useState(unit);
    const cards = [
        ['Total medis', totals.medics], ['Total transaksi', totals.transactions],
        ['Total item', totals.items], ['Total pendapatan', money(totals.revenue)],
        ['Total bonus 40%', money(totals.bonus)],
    ];
    return <><Head title="Weekly Payroll Summary" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">Weekly Payroll Summary</h1>
                <p className="text-muted-foreground mt-1 text-sm">Ringkasan transaksi dan bonus medis per periode.</p></header>
            <Card><CardContent>
                <form className="flex flex-wrap items-end gap-3" onSubmit={event => {
                    event.preventDefault();
                    router.get('/dashboard/payroll-summary', {
                        range: selected, unit: selectedUnit, ...(selected === 'custom' ? { from, to } : {}),
                    }, { preserveScroll: true });
                }}>
                    <label className="grid gap-2 text-sm">Periode
                        <FormSelect className={nativeSelectClass()} value={selected}
                            onValueChange={selectedValue => setSelected(selectedValue)}>
                            {ranges.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                        </FormSelect>
                    </label>
                    {selected === 'custom' && <>
                        <label className="grid gap-2 text-sm">Dari tanggal<Input type="date" required value={from} onChange={event => setFrom(event.target.value)} /></label>
                        <label className="grid gap-2 text-sm">Sampai tanggal<Input type="date" required min={from} value={to} onChange={event => setTo(event.target.value)} /></label>
                    </>}
                    {can_choose_unit && <label className="grid gap-2 text-sm">Unit
                        <FormSelect className={nativeSelectClass()} value={selectedUnit} onValueChange={selectedValue => setSelectedUnit(selectedValue)}>
                            <option value="roxwood">Roxwood</option><option value="alta">Alta</option>
                        </FormSelect>
                    </label>}
                    <Button type="submit">Terapkan</Button>
                </form>
            </CardContent></Card>
            <p className="text-muted-foreground text-sm">{start} – {finish} · {unit}</p>
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
                {cards.map(([label, value]) => <Card key={label}><CardContent className="space-y-2">
                    <p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p>
                </CardContent></Card>)}
            </div>
        </main>
    </AppShell></>;
}
