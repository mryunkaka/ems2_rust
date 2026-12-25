import { ActiveThreatsPanel, LoadPanel } from './load-panels';
import { MetricTile } from './metric-tile';
import { NetworkFlowPanel, ThreatVectorsPanel } from './network-panels';
import { metricCards, type DashboardData } from '../data';
import { WeeklySummaryPanel } from './weekly-summary-panel';
import { DutyRankingPanel, PharmacyPanel, SalaryRankingPanel } from './operational-panels';

export function SecurityDashboard({ dashboard }: { dashboard: DashboardData }) {
    return (
        <div className="text-foreground @container mx-auto flex w-full max-w-7xl flex-col gap-4">
            <WeeklySummaryPanel dashboard={dashboard} />
            <section aria-label="Ringkasan EMS" className="grid grid-cols-1 gap-4 @3xl:grid-cols-2 @6xl:grid-cols-4">
                {metricCards(dashboard).map((metric) => <MetricTile key={metric.id} metric={metric} />)}
            </section>
            <section aria-label="Statistik rekam medis" className="grid grid-cols-1 gap-4 @5xl:grid-cols-2">
                <ThreatVectorsPanel recordsByType={dashboard.records_by_type} />
                <NetworkFlowPanel monthlyRecords={dashboard.monthly_records} />
            </section>
            <section aria-label="Operasional EMS" className="grid grid-cols-1 gap-4 @5xl:grid-cols-[minmax(0,2fr)_minmax(300px,1fr)]">
                <LoadPanel unitStaff={dashboard.active_staff_by_unit} />
                <ActiveThreatsPanel dashboard={dashboard} />
            </section>
            <section aria-label="Rekap farmasi dan duty" className="grid grid-cols-1 gap-4 @5xl:grid-cols-2">
                <PharmacyPanel pharmacy={dashboard.pharmacy} />
                <DutyRankingPanel ranking={dashboard.duty_ranking} />
            </section>
            {dashboard.salary_ranking && (
                <section aria-label="Ranking gaji" className="grid grid-cols-1 gap-4">
                    <SalaryRankingPanel salary={dashboard.salary_ranking} />
                </section>
            )}
        </div>
    );
}
