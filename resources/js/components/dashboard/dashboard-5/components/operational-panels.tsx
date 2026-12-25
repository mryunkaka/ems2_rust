import { Badge } from '@/components/reui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { type ChartPoint } from '../data';
import { PanelCorners, PanelHeading } from './panel-heading';

type PharmacySummary = { last_30_days_total: number; breakdown: ChartPoint[] };
type DutyEntry = { full_name: string; hours: number };
type SalarySummary = { period_label: string; ranking: { full_name: string; amount: number }[] };

export function PharmacyPanel({ pharmacy }: { pharmacy: PharmacySummary }) {
    const max = Math.max(1, ...pharmacy.breakdown.map((item) => item.value));

    return (
        <Card className="relative h-full overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="space-y-5 p-4">
                <div className="flex items-start justify-between gap-3">
                    <PanelHeading title="Rekap Farmasi" description="Aktivitas 30 hari terakhir" />
                    <Badge variant="info-light" radius="full">{pharmacy.last_30_days_total.toLocaleString()} aktivitas</Badge>
                </div>
                {pharmacy.breakdown.length ? (
                    <div className="space-y-4">
                        {pharmacy.breakdown.map((item) => (
                            <div key={item.label} className="space-y-2">
                                <div className="flex items-center justify-between gap-3 text-sm">
                                    <span className="truncate font-medium">{item.label}</span>
                                    <span className="tabular-nums text-muted-foreground">{item.value.toLocaleString()}</span>
                                </div>
                                <div className="bg-muted h-1.5 overflow-hidden rounded-full">
                                    <div className="bg-emerald-500 h-full rounded-full" style={{ width: `${(item.value / max) * 100}%` }} />
                                </div>
                            </div>
                        ))}
                    </div>
                ) : <p className="text-muted-foreground py-6 text-sm">Belum ada aktivitas farmasi dalam 30 hari terakhir.</p>}
            </CardContent>
        </Card>
    );
}

export function DutyRankingPanel({ ranking }: { ranking: DutyEntry[] }) {
    return (
        <Card className="relative h-full overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="space-y-5 p-4">
                <PanelHeading title="Ranking Duty Farmasi" description="Jam online bulan ini" />
                {ranking.length ? (
                    <ol className="divide-border divide-y">
                        {ranking.map((item, index) => (
                            <li key={`${item.full_name}-${index}`} className="flex items-center gap-3 py-2.5 first:pt-0 last:pb-0">
                                <span className={`flex size-7 shrink-0 items-center justify-center rounded-full text-xs font-semibold ${index === 0 ? 'bg-primary text-primary-foreground' : 'bg-muted text-muted-foreground'}`}>
                                    {index + 1}
                                </span>
                                <span className="min-w-0 flex-1 truncate text-sm font-medium">{item.full_name}</span>
                                <span className="shrink-0 text-sm tabular-nums text-muted-foreground">{item.hours.toLocaleString('id-ID', { maximumFractionDigits: 1 })} jam</span>
                            </li>
                        ))}
                    </ol>
                ) : <p className="text-muted-foreground py-6 text-sm">Belum ada sesi duty bulan ini.</p>}
            </CardContent>
        </Card>
    );
}

export function SalaryRankingPanel({ salary }: { salary: SalarySummary }) {
    const currency = new Intl.NumberFormat('id-ID', { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 });

    return (
        <Card className="relative overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="space-y-5 p-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <PanelHeading title="Ranking Gaji" description="Periode gaji terbaru" />
                    <Badge variant="secondary" radius="full">{salary.period_label}</Badge>
                </div>
                {salary.ranking.length ? (
                    <ol className="grid gap-x-8 md:grid-cols-2">
                        {salary.ranking.map((item, index) => (
                            <li key={`${item.full_name}-${index}`} className="border-border flex items-center gap-3 border-b py-2.5">
                                <span className={`flex size-7 shrink-0 items-center justify-center rounded-full text-xs font-semibold ${index === 0 ? 'bg-primary text-primary-foreground' : 'bg-muted text-muted-foreground'}`}>
                                    {index + 1}
                                </span>
                                <span className="min-w-0 flex-1 truncate text-sm font-medium">{item.full_name}</span>
                                <span className="shrink-0 text-sm font-semibold tabular-nums">{currency.format(item.amount)}</span>
                            </li>
                        ))}
                    </ol>
                ) : <p className="text-muted-foreground py-6 text-sm">Belum ada data gaji untuk periode terbaru.</p>}
            </CardContent>
        </Card>
    );
}
