import { Head, usePage } from '@inertiajs/react';

import { AppShell } from '@/components/app-shell/app-shell';
import { SecurityDashboard } from '@/components/dashboard/dashboard-5/components/security-dashboard';
import type { DashboardData } from '@/components/dashboard/dashboard-5/data';
import { TooltipProvider } from '@/components/ui/tooltip';

export default function Dashboard({ dashboard }: { dashboard: DashboardData }) {
    const { status } = usePage<{ status?: string }>().props;
    return (
        <>
            <Head title="Dashboard" />
            <TooltipProvider>
                <AppShell>
                    <main className="bg-background min-h-full w-full p-3 sm:p-4 lg:p-6">
                        {status && <p role="status" className="mb-4 rounded-xl border p-3 text-sm">{status}</p>}
                        <SecurityDashboard dashboard={dashboard} />
                    </main>
                </AppShell>
            </TooltipProvider>
        </>
    );
}
