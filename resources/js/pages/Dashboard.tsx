import { router } from '@inertiajs/react';
import { Link } from '@inertiajs/react';

type Props = {
    user: {
        name: string;
        role: string;
        unit: string;
        division: string;
        position: string;
        canViewAllUnits: boolean;
    };
    canViewMedicalCenterMonitor: boolean;
    cutiInfo?: { onCuti: true; message: string } | null;
};

export default function Dashboard({ user, canViewMedicalCenterMonitor, cutiInfo }: Props) {
    return (
        <main className="min-h-screen bg-slate-100 p-6 text-slate-900 md:p-12">
            <section className="mx-auto max-w-5xl rounded-2xl bg-white p-8 shadow-sm">
                <header className="flex flex-wrap items-start justify-between gap-4">
                    <div>
                        <p className="text-sm font-semibold uppercase tracking-widest text-sky-700">EMS2</p>
                        <h1 className="mt-2 text-3xl font-bold">Selamat datang, {user.name}</h1>
                    </div>
                    <button
                        onClick={() => router.post('/auth/logout.php')}
                        className="rounded-lg border border-slate-300 px-4 py-2 text-sm font-semibold hover:bg-slate-50"
                    >
                        Keluar
                    </button>
                </header>
                {cutiInfo?.onCuti && (
                    <p role="status" className="mt-6 rounded-xl border border-amber-300 bg-amber-50 p-4 text-amber-950">
                        {cutiInfo.message}
                    </p>
                )}
                <dl className="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    <div className="rounded-xl bg-slate-50 p-4">
                        <dt className="text-sm text-slate-500">Peran</dt>
                        <dd className="mt-1 font-semibold">{user.role}</dd>
                    </div>
                    <div className="rounded-xl bg-slate-50 p-4">
                        <dt className="text-sm text-slate-500">Unit</dt>
                        <dd className="mt-1 font-semibold">{user.unit}</dd>
                    </div>
                    <div className="rounded-xl bg-slate-50 p-4">
                        <dt className="text-sm text-slate-500">Divisi</dt>
                        <dd className="mt-1 font-semibold">{user.division || 'Belum ditentukan'}</dd>
                    </div>
                    <div className="rounded-xl bg-slate-50 p-4">
                        <dt className="text-sm text-slate-500">Posisi</dt>
                        <dd className="mt-1 font-semibold">{user.position || 'Belum ditentukan'}</dd>
                    </div>
                    <div className="rounded-xl bg-slate-50 p-4">
                        <dt className="text-sm text-slate-500">Cakupan unit</dt>
                        <dd className="mt-1 font-semibold">
                            {user.canViewAllUnits ? 'Dapat melihat semua unit' : `Unit ${user.unit}`}
                        </dd>
                    </div>
                </dl>
                {canViewMedicalCenterMonitor && (
                    <nav aria-label="Dashboard" className="mt-8 border-t border-slate-200 pt-6">
                        <h2 className="text-sm font-semibold uppercase tracking-wide text-slate-500">Medis</h2>
                        <Link
                            href="/dashboard/medical_center_records_monitor.php"
                            className="mt-3 inline-flex rounded-lg bg-sky-50 px-4 py-3 font-semibold text-sky-900 hover:bg-sky-100"
                        >
                            Monitoring Rekam Medis GET
                        </Link>
                    </nav>
                )}
            </section>
        </main>
    );
}
