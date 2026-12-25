import { Head, Link } from '@inertiajs/react';
import { ClipboardList, HeartPulse, Pill, Stethoscope } from 'lucide-react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Card, CardContent } from '@/components/ui/card';

type Rate = {
    id: number; category: string; name: string; location: string | null; cash: number; cash_max: number;
    billing: number; billing_max: number; duration: number | null; notes: string | null;
};
type Package = { id: number; name: string; price: number; bandage: number; ifaks: number; painkiller: number };
type Props = { rates: Rate[]; packages: Package[]; unit: string; can_choose_unit: boolean };
const sections = [
    ['PERTOLONGAN', 'Pertolongan Pertama (Pingsan)'], ['TREATMENT', 'Perawatan Luka (Treatment)'],
    ['OPERASI', 'Operasi'], ['RAWAT_INAP', 'Rawat Inap (per-hari)'], ['SURAT', 'Pembuatan Surat'],
    ['KEMATIAN', 'Kematian'], ['OPERASI_PLASTIK', 'Operasi Plastik'],
] as const;
function money(value: number) { return '$' + value.toLocaleString('id-ID'); }
function amount(value: number, maximum: number) {
    return maximum > value ? `${money(value)} – ${money(maximum)}` : money(value);
}
function nameFor(rate: Rate) {
    if (rate.category === 'PERTOLONGAN' && rate.location) {
        const locations: Record<string, string> = {
            'Gunung / Laut': 'Area Gunung / Laut', 'Paleto/Roxwood': 'Area Paleto', 'Zona Perang': 'Zona Perang',
            'Zona UFC': 'Zona UFC', 'Rumah Sakit': 'Dalam Rumah Sakit',
        };
        return locations[rate.location] ?? rate.location;
    }
    if (rate.category === 'TREATMENT' && rate.location) return rate.location === 'Rumah Sakit' ? 'Dalam Rumah Sakit' : 'Di luar Rumah Sakit';
    if (rate.category === 'RAWAT_INAP') return rate.name.replace(/^Rawat Inap /i, '');
    if (rate.category === 'OPERASI_PLASTIK') return rate.cash > 0 ? 'Cash' : 'Billing';
    return rate.name;
}
function payment(rate: Rate) {
    return [
        rate.cash > 0 ? `Cash ${amount(rate.cash, rate.cash_max)}` : '',
        rate.billing > 0 ? `Billing ${amount(rate.billing, rate.billing_max)}` : '',
    ].filter(Boolean).join(' + ');
}

export default function HospitalRegulations({ rates, packages, unit, can_choose_unit }: Props) {
    const unitName = unit === 'alta' ? 'Alta' : 'Roxwood';
    const extra = rates.filter((rate) => rate.category === 'PERTOLONGAN' && !rate.location);
    const other = rates.filter((rate) => !sections.some(([key]) => key === rate.category));
    const groups = [...sections, ...(other.length ? [['OTHER', 'Regulasi Lainnya'] as const] : [])];
    return <>
        <Head title={`${unitName} Hospital Regulations`} />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="space-y-1">
                    <p className="text-muted-foreground flex items-center gap-2 text-sm"><Stethoscope className="size-4" /> {unitName} Hospital</p>
                    <h1 className="text-2xl font-semibold tracking-tight">{unitName} Hospital Regulations</h1>
                    <p className="text-muted-foreground text-sm">Daftar tarif layanan medis dan paket farmasi.</p>
                </header>
                {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                    {['roxwood', 'alta'].map((option) => <Link key={option} href={`/dashboard/hospital-regulations?unit=${option}`}
                        aria-current={unit === option ? 'page' : undefined}
                        className={unit === option ? 'bg-primary text-primary-foreground rounded-full px-4 py-2 text-sm' : 'border-border rounded-full border px-4 py-2 text-sm'}>
                        {option === 'alta' ? 'Alta' : 'Roxwood'}
                    </Link>)}
                </nav>}
                <div className="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
                    {groups.map(([key, label]) => {
                        const items = key === 'OTHER' ? other : rates.filter((rate) => rate.category === key && (key !== 'PERTOLONGAN' || rate.location));
                        return <Card key={key} className="h-fit">
                            <div className="px-6"><h2 className="flex items-center gap-2 text-base font-semibold"><HeartPulse className="text-primary size-5" /> {label}</h2></div>
                            <CardContent className="space-y-2">
                                {items.map((rate) => <div key={rate.id} className="flex flex-wrap items-start justify-between gap-2 rounded-xl border p-3">
                                    <div><p className="text-sm font-medium">{nameFor(rate)}</p>
                                        <p className="text-muted-foreground text-xs">{payment(rate)}</p></div>
                                    <span className="text-sm font-semibold">{money(rate.cash + rate.billing)}</span>
                                </div>)}
                                {key === 'TREATMENT' && extra.length > 0 && <div className="space-y-2 border-t pt-3">
                                    <p className="text-sm font-medium">Tambahan penanganan</p>
                                    {extra.map((rate) => <div key={rate.id} className="text-muted-foreground text-sm">{rate.name} · {payment(rate)}</div>)}
                                </div>}
                                {key === 'RAWAT_INAP' && <p className="text-muted-foreground text-xs">1 hari = {items.find((rate) => rate.duration)?.duration ?? 15} menit</p>}
                                {!items.length && <p className="text-muted-foreground text-sm">Belum ada tarif.</p>}
                            </CardContent>
                        </Card>;
                    })}
                    <Card className="h-fit">
                        <div className="px-6"><h2 className="flex items-center gap-2 text-base font-semibold"><Pill className="text-primary size-5" /> Regulasi Farmasi</h2></div>
                        <CardContent className="space-y-2">
                            <p className="text-muted-foreground text-sm">1 hari hanya diperbolehkan membeli 1 paket.</p>
                            {packages.map((item) => <div key={item.id} className="rounded-xl border p-3">
                                <div className="flex items-center justify-between gap-2"><p className="text-sm font-medium">{item.name}</p><span className="text-sm font-semibold">{money(item.price)}</span></div>
                                <p className="text-muted-foreground mt-1 flex items-center gap-1 text-xs"><ClipboardList className="size-3" /> Bandage {item.bandage} · IFAKS {item.ifaks} · Painkiller {item.painkiller}</p>
                            </div>)}
                        </CardContent>
                    </Card>
                </div>
            </main>
        </AppShell>
    </>;
}
