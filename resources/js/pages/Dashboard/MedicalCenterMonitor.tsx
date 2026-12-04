import { Form } from '@inertiajs/react';

type Run = {
    status: string;
    pages_fetched: number;
    records_received: number;
    records_stored: number;
    records_skipped: number;
    started_at: string | null;
    finished_at: string | null;
};

type Props = {
    monitoringAvailable: boolean;
    latest: Run | null;
    stateCounts: Record<string, number>;
    status?: string | null;
    error?: string | null;
};

const states = [
    ['synced', 'Synced'],
    ['needs_review', 'Needs review'],
    ['stale', 'Stale'],
] as const;

export default function MedicalCenterMonitor({ monitoringAvailable, latest, stateCounts, status, error }: Props) {
    return (
        <main className="min-h-screen bg-slate-100 p-6 text-slate-900 md:p-12">
            <section className="mx-auto max-w-5xl rounded-2xl bg-white p-8 shadow-sm">
                <p className="text-sm font-semibold uppercase tracking-widest text-sky-700">Operasional</p>
                <h1 className="mt-2 text-3xl font-bold">Monitoring GET Medical Center</h1>
                <p className="mt-2 text-slate-600">
                    Status cache untuk hospital=roxwood. Data pasien tidak ditampilkan.
                </p>

                {status && (
                    <p role="status" className="mt-6 rounded-xl bg-emerald-50 p-4 text-emerald-900">
                        {status}
                    </p>
                )}
                {error && (
                    <p role="alert" className="mt-6 rounded-xl bg-rose-50 p-4 text-rose-900">
                        {error}
                    </p>
                )}

                {!monitoringAvailable && (
                    <p role="status" className="mt-6 rounded-xl bg-amber-50 p-4 text-amber-900">
                        Tabel monitoring belum tersedia di database ini.
                    </p>
                )}

                <div className="mt-8 grid gap-4 sm:grid-cols-3">
                    {states.map(([key, label]) => (
                        <article key={key} className="rounded-xl bg-slate-50 p-5">
                            <h2 className="text-sm text-slate-500">{label}</h2>
                            <p className="mt-2 text-3xl font-bold">{stateCounts[key] ?? 0}</p>
                        </article>
                    ))}
                </div>

                <section className="mt-8 rounded-xl border border-slate-200 p-5">
                    <div className="flex flex-wrap items-center justify-between gap-4">
                        <h2 className="font-semibold">GET pull terakhir</h2>
                        <Form action="/dashboard/medical_center_records_monitor.php" method="post">
                            {({ processing }) => (
                                <>
                                    <input type="hidden" name="action" value="manual_pull" />
                                    <button
                                        type="submit"
                                        disabled={processing || !monitoringAvailable}
                                        className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-semibold text-white hover:bg-sky-800 disabled:cursor-not-allowed disabled:opacity-50"
                                    >
                                        {processing ? 'Menarik data…' : 'Jalankan GET pull'}
                                    </button>
                                </>
                            )}
                        </Form>
                    </div>
                    {latest ? (
                        <dl className="mt-4 grid gap-4 sm:grid-cols-2">
                            <Value label="Status" value={latest.status} />
                            <Value label="Mulai" value={latest.started_at ?? '—'} />
                            <Value label="Selesai" value={latest.finished_at ?? '—'} />
                            <Value label="Halaman" value={latest.pages_fetched} />
                            <Value label="Response" value={latest.records_received} />
                            <Value label="Disimpan/diperbarui" value={latest.records_stored} />
                            <Value label="Dilewati" value={latest.records_skipped} />
                        </dl>
                    ) : (
                        <p className="mt-3 text-sm text-slate-600">Belum ada hasil pull.</p>
                    )}
                </section>
            </section>
        </main>
    );
}

function Value({ label, value }: { label: string; value: string | number }) {
    return (
        <div>
            <dt className="text-sm text-slate-500">{label}</dt>
            <dd className="mt-1 font-semibold">{value}</dd>
        </div>
    );
}
