import type { ComponentProps } from 'react';
import type { Badge } from '@/components/reui/badge';

export type ChartPoint = { label: string; value: number };

export type DashboardData = {
    full_name: string;
    unit_code: string | null;
    stats: {
        active_staff: number;
        verified_staff: number;
        medical_records: number;
        records_this_month: number;
        pending_registrations: number;
        stale_sync: number;
        review_sync: number;
    };
    monthly_records: ChartPoint[];
    records_by_type: ChartPoint[];
    active_staff_by_unit: ChartPoint[];
    pharmacy: { last_30_days_total: number; breakdown: ChartPoint[] };
    duty_ranking: { full_name: string; photo_url: string | null; hours: number }[];
    salary_ranking: { start: string; end: string; estimated: boolean; ranking: { full_name: string; photo_url: string | null; amount: number }[] } | null;
    can_choose_unit: boolean;
    weekly_unit: string;
    pharmacy_winners?: { label: string; medic: string | null; photo_url: string | null; bonus: number }[];
    weekly: {
        range: string; start: string; end: string; pharmacy: ChartPoint[]; medical: ChartPoint[];
        weeks: { start: string; end: string; income: number; winner: string | null; photo_url: string | null; bonus: number }[];
    };
};

export type MetricTone = 'danger' | 'success' | 'warning' | 'info';

const date = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'Asia/Jakarta' });

export function formatDate(value: string) {
    return date.format(new Date(value + 'T12:00:00Z'));
}

export type MetricCard = {
    id: string;
    title: string;
    label: string;
    value: string;
    delta: string;
    deltaVariant: ComponentProps<typeof Badge>['variant'];
    detail: string;
    tone: MetricTone;
    sparkline: number[];
};

export function metricCards(dashboard: DashboardData): MetricCard[] {
    const { stats, monthly_records: monthly } = dashboard;
    const trend = monthly.map((point) => point.value);

    return [
        {
            id: 'active-staff', title: 'Tenaga Medis Aktif', label: 'SDM rumah sakit',
            value: stats.active_staff.toLocaleString(), delta: 'Aktif', deltaVariant: 'success-light',
            detail: `${stats.verified_staff.toLocaleString()} terverifikasi`, tone: 'success', sparkline: [],
        },
        {
            id: 'medical-records', title: 'Rekam Medis', label: 'Semua data tersimpan',
            value: stats.medical_records.toLocaleString(), delta: 'Total', deltaVariant: 'info-light',
            detail: 'dari database', tone: 'info', sparkline: trend,
        },
        {
            id: 'records-this-month', title: 'Rekam Medis Bulan Ini', label: 'Periode berjalan',
            value: stats.records_this_month.toLocaleString(), delta: 'Bulan ini', deltaVariant: 'primary-light',
            detail: 'data terbaru', tone: 'warning', sparkline: trend,
        },
        {
            id: 'pending-registrations', title: 'Pendaftaran Menunggu', label: 'Perlu verifikasi admin',
            value: stats.pending_registrations.toLocaleString(), delta: 'Tinjau', deltaVariant: 'warning-light',
            detail: 'akun aktif', tone: stats.pending_registrations ? 'warning' : 'success', sparkline: [],
        },
    ];
}
