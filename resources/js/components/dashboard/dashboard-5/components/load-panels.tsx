import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { Badge } from '@/components/reui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { ChartTooltip } from './chart-tooltip';
import { type ChartPoint, type DashboardData } from '../data';
import { PanelCorners, PanelHeading } from './panel-heading';

export function LoadPanel({ unitStaff }: { unitStaff: ChartPoint[] }) {
    const total = unitStaff.reduce((sum, unit) => sum + unit.value, 0);
    return (
        <Card className="relative h-full overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="flex h-full min-h-80 flex-col p-4">
                <div className="flex flex-wrap items-start justify-between gap-4">
                    <PanelHeading title="Tenaga Medis per Unit" description="Jumlah akun aktif" />
                    <Badge variant="info-light" radius="full">{total.toLocaleString()} staf aktif</Badge>
                </div>
                <div className="mt-auto h-60 pt-5">
                    {unitStaff.length ? (
                        <ResponsiveContainer width="100%" height="100%">
                            <BarChart accessibilityLayer data={unitStaff} margin={{ top: 10, right: 8, bottom: 0, left: 0 }} barCategoryGap={8}>
                                <CartesianGrid vertical={false} stroke="var(--border)" strokeDasharray="3 3" />
                                <XAxis dataKey="label" axisLine={false} tickLine={false} tickMargin={10} tick={{ fontSize: 10 }} />
                                <YAxis hide allowDecimals={false} />
                                <Tooltip content={({ active, payload, label }) => <ChartTooltip active={active} payload={payload} label={label} />} />
                                <Bar dataKey="value" name="Staf aktif" fill="var(--color-amber-500)" radius={[5, 5, 5, 5]} isAnimationActive={false} />
                            </BarChart>
                        </ResponsiveContainer>
                    ) : <p className="text-muted-foreground flex h-full items-center justify-center text-sm">Belum ada data unit.</p>}
                </div>
            </CardContent>
        </Card>
    );
}

export function ActiveThreatsPanel({ dashboard }: { dashboard: DashboardData }) {
    const queue = [
        { id: 'registrations', label: 'Pendaftaran belum diverifikasi', value: dashboard.stats.pending_registrations, tone: 'bg-amber-500' },
        { id: 'review', label: 'Sinkronisasi perlu ditinjau', value: dashboard.stats.review_sync, tone: 'bg-red-500' },
        { id: 'stale', label: 'Data sinkronisasi tertunda', value: dashboard.stats.stale_sync, tone: 'bg-blue-500' },
    ];
    const max = Math.max(1, ...queue.map((item) => item.value));

    return (
        <Card className="relative overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="space-y-5 p-4">
                <PanelHeading title="Perlu Perhatian" description="Antrean dan sinkronisasi database" />
                <div className="space-y-5">
                    {queue.map((item) => (
                        <div key={item.id} className="space-y-2.5">
                            <div className="flex items-start justify-between gap-3">
                                <span className="text-sm font-medium">{item.label}</span>
                                <span className="text-sm font-semibold tabular-nums">{item.value.toLocaleString()}</span>
                            </div>
                            <div className="bg-muted h-1.5 overflow-hidden rounded-full">
                                <div className={`${item.tone} h-full rounded-full`} style={{ width: `${(item.value / max) * 100}%` }} />
                            </div>
                        </div>
                    ))}
                </div>
                <div className="border-border border-t pt-3 text-xs text-muted-foreground">
                    Data dihitung saat halaman dibuka.
                </div>
            </CardContent>
        </Card>
    );
}
