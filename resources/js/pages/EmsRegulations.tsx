import { HospitalName } from '@/components/hospital';
import { Head, usePage } from '@inertiajs/react';
import { ClipboardList } from 'lucide-react';
import type { ComponentProps } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import MedicalRegulations from './MedicalRegulations';
import PharmacyPackages from './PharmacyPackages';

type Props = Pick<ComponentProps<typeof PharmacyPackages>, 'packages' | 'unit' | 'can_choose_unit'>
    & Pick<ComponentProps<typeof MedicalRegulations>, 'regulations'>;

export default function EmsRegulations({ packages, regulations, unit, can_choose_unit }: Props) {
    const { status } = usePage<{ status?: string }>().props;

    return (
        <>
            <Head title="EMS Regulations" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-6 p-3 sm:p-4 lg:p-6">
                    <header className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><ClipboardList className="size-4" /> <HospitalName /> Hospital</p>
                        <h1 className="text-2xl font-semibold tracking-tight">EMS Regulations</h1>
                        <p className="text-muted-foreground text-sm">Manajemen paket farmasi dan regulasi medis.</p>
                    </header>
                    {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                    <PharmacyPackages packages={packages} unit={unit} can_choose_unit={can_choose_unit} can_manage embedded />
                    <MedicalRegulations regulations={regulations} unit={unit} can_manage embedded />
                </main>
            </AppShell>
        </>
    );
}
