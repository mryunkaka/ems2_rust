import { Head, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { IdentityScannerForm } from '@/components/identity-scanner-form';

export default function IdentityScanner() {
    const { status } = usePage<{status?:string}>().props;
    return <><Head title="Identity Scanner" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Identity Scanner</h1>
            <p className="text-muted-foreground text-sm">Pindai dan periksa identitas sebelum menyimpan versi data.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <IdentityScannerForm />
    </main></AppShell></>;
}
