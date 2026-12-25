import { Area, AreaChart, Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { Card, CardContent } from '@/components/ui/card';
import { ChartTooltip } from './chart-tooltip';
import { type ChartPoint } from '../data';
import { PanelCorners, PanelHeading } from './panel-heading';

const grid = { vertical: false, stroke: 'var(--border)', strokeDasharray: '3 3', strokeOpacity: 0.75 };

export function ThreatVectorsPanel({ recordsByType }: { recordsByType: ChartPoint[] }) {
    return (
        <Card className="relative overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="flex min-h-80 flex-col gap-5 p-4">
                <PanelHeading title="Rekam Medis per Jenis Operasi" description="Distribusi data pada database" />
                {recordsByType.length ? (
                    <div className="h-60 w-full min-w-0">
                        <ResponsiveContainer width="100%" height="100%">
                            <BarChart accessibilityLayer data={recordsByType} margin={{ top: 8, right: 8, bottom: 0, left: 8 }}>
                                <CartesianGrid {...grid} />
                                <XAxis dataKey="label" axisLine={false} tickLine={false} tickMargin={10} tick={{ fontSize: 10 }} />
                                <YAxis hide allowDecimals={false} />
                                <Tooltip content={({ active, payload, label }) => <ChartTooltip active={active} payload={payload} label={label} />} />
                                <Bar dataKey="value" name="Rekam medis" fill="var(--color-blue-600)" radius={[5, 5, 0, 0]} isAnimationActive={false} />
                            </BarChart>
                        </ResponsiveContainer>
                    </div>
                ) : <p className="text-muted-foreground flex flex-1 items-center justify-center text-sm">Belum ada rekam medis.</p>}
            </CardContent>
        </Card>
    );
}

export function NetworkFlowPanel({ monthlyRecords }: { monthlyRecords: ChartPoint[] }) {
    const total = monthlyRecords.reduce((sum, item) => sum + item.value, 0);
    return (
        <Card className="relative overflow-hidden p-0">
            <PanelCorners />
            <CardContent className="flex min-h-80 flex-col gap-5 p-4">
                <div className="flex items-start justify-between gap-3">
                    <PanelHeading title="Aktivitas Rekam Medis" description="Enam bulan terakhir" />
                    <span className="bg-success/10 text-success rounded-full px-2.5 py-1 text-xs font-medium">{total.toLocaleString()} catatan</span>
                </div>
                <div className="h-60 w-full min-w-0">
                    <ResponsiveContainer width="100%" height="100%">
                        <AreaChart accessibilityLayer data={monthlyRecords} margin={{ top: 20, right: 8, bottom: 0, left: 0 }}>
                            <CartesianGrid {...grid} />
                            <XAxis dataKey="label" axisLine={false} tickLine={false} tickMargin={8} />
                            <YAxis hide allowDecimals={false} />
                            <Tooltip content={({ active, payload, label }) => <ChartTooltip active={active} payload={payload} label={label} />} />
                            <defs>
                                <linearGradient id="dashboard-medical-records" x1="0" y1="0" x2="0" y2="1">
                                    <stop offset="0%" stopColor="var(--color-emerald-500)" stopOpacity={0.35} />
                                    <stop offset="100%" stopColor="var(--color-emerald-500)" stopOpacity={0.02} />
                                </linearGradient>
                            </defs>
                            <Area dataKey="value" name="Rekam medis" type="monotone" stroke="var(--color-emerald-500)" fill="url(#dashboard-medical-records)" strokeWidth={2} isAnimationActive={false} />
                        </AreaChart>
                    </ResponsiveContainer>
                </div>
            </CardContent>
        </Card>
    );
}
