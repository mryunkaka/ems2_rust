import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

type LoginFields = {
    full_name: string;
    pin: string;
    login_unit: string;
};

export default function Login({ error, unit }: { error?: string | null; unit: string }) {
    const form = useForm<LoginFields>({ full_name: '', pin: '', login_unit: unit });

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post('/auth/login_process.php');
    }

    return (
        <main className="flex min-h-screen items-center justify-center bg-slate-950 px-4 py-10 text-slate-900">
            <section className="w-full max-w-md rounded-3xl bg-white p-8 shadow-2xl">
                <div className="mb-8 text-center">
                    <p className="text-sm font-bold uppercase tracking-[0.2em] text-sky-700">Roxwood Hospital</p>
                    <h1 className="mt-3 text-2xl font-bold">Masuk ke EMS2</h1>
                    <p className="mt-2 text-sm text-slate-600">Gunakan nama lengkap dan PIN 4 digit.</p>
                </div>
                {(error || form.errors.full_name || form.errors.pin) && (
                    <p role="alert" className="mb-5 rounded-xl bg-red-50 p-3 text-sm text-red-800">
                        {error || form.errors.full_name || form.errors.pin}
                    </p>
                )}
                <form onSubmit={submit} className="space-y-5">
                    <input type="hidden" name="login_unit" value={form.data.login_unit} />
                    <label className="block text-sm font-semibold">
                        Nama lengkap
                        <input
                            required
                            autoComplete="username"
                            autoCapitalize="words"
                            value={form.data.full_name}
                            onChange={(event) => form.setData('full_name', event.target.value)}
                            className="mt-2 w-full rounded-xl border border-slate-300 px-4 py-3 font-normal"
                        />
                    </label>
                    <label className="block text-sm font-semibold">
                        PIN
                        <input
                            required
                            inputMode="numeric"
                            type="password"
                            autoComplete="current-password"
                            maxLength={4}
                            pattern="[0-9]{4}"
                            value={form.data.pin}
                            onChange={(event) => form.setData('pin', event.target.value)}
                            className="mt-2 w-full rounded-xl border border-slate-300 px-4 py-3 font-normal"
                        />
                    </label>
                    <button
                        disabled={form.processing}
                        className="w-full rounded-xl bg-emerald-700 px-4 py-3 font-bold text-white disabled:opacity-60"
                    >
                        {form.processing ? 'Memeriksa…' : 'Masuk'}
                    </button>
                </form>
            </section>
        </main>
    );
}
