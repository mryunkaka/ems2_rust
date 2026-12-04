import { router, useForm } from '@inertiajs/react';
import { useState } from 'react';
import type { FormEvent } from 'react';

type LoginFields = {
    full_name: string;
    pin: string;
    login_unit: string;
};

type RegistrationFields = {
    full_name: string;
    pin: string;
    citizen_id: string;
    no_hp_ic: string;
    jenis_kelamin: string;
    batch: string;
    unit_code: string;
    file_ktp: File | null;
    file_skb: File | null;
    file_sim: File | null;
    file_kta: File | null;
    sertifikat_heli: File | null;
    sertifikat_operasi: File | null;
    academy_doc_name: string[];
    academy_doc_file: (File | null)[];
};

export default function Login({
    confirm = false,
    error,
    success,
    unit,
}: {
    confirm?: boolean;
    error?: string | null;
    success?: string | null;
    unit: string;
}) {
    const form = useForm<LoginFields>({ full_name: '', pin: '', login_unit: unit });
    const registration = useForm<RegistrationFields>({
        full_name: '',
        pin: '',
        citizen_id: '',
        no_hp_ic: '',
        jenis_kelamin: '',
        batch: '',
        unit_code: unit,
        file_ktp: null,
        file_skb: null,
        file_sim: null,
        file_kta: null,
        sertifikat_heli: null,
        sertifikat_operasi: null,
        academy_doc_name: [],
        academy_doc_file: [],
    });
    const [showRegister, setShowRegister] = useState(false);

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post('/auth/login_process.php');
    }

    function submitRegistration(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        registration.transform((data) => ({
            ...data,
            academy_doc_name: data.academy_doc_file.flatMap((file, index) =>
                file ? [data.academy_doc_name[index] ?? ''] : [],
            ),
            academy_doc_file: data.academy_doc_file.filter((file): file is File => file !== null),
        }));
        registration.post('/auth/register_process.php', { forceFormData: true });
    }

    function setDoc(index: number, field: 'academy_doc_name' | 'academy_doc_file', value: string | File | null) {
        if (field === 'academy_doc_name') {
            const names = [...registration.data.academy_doc_name];
            names[index] = typeof value === 'string' ? value : '';
            registration.setData('academy_doc_name', names);
        } else {
            const files = [...registration.data.academy_doc_file];
            files[index] = value instanceof File ? value : null;
            registration.setData('academy_doc_file', files);
        }
    }

    return (
        <main className="flex min-h-screen items-center justify-center bg-slate-950 px-4 py-10 text-slate-900">
            <section className="w-full max-w-md rounded-3xl bg-white p-8 shadow-2xl">
                <div className="mb-8 text-center">
                    <p className="text-sm font-bold uppercase tracking-[0.2em] text-sky-700">Roxwood Hospital</p>
                    <h1 className="mt-3 text-2xl font-bold">Masuk ke EMS2</h1>
                    <p className="mt-2 text-sm text-slate-600">Gunakan nama lengkap dan PIN 4 digit.</p>
                </div>
                {success && (
                    <p role="status" className="mb-5 rounded-xl bg-emerald-50 p-3 text-sm text-emerald-800">
                        {success}
                    </p>
                )}
                {(error || form.errors.full_name || form.errors.pin) && !showRegister && (
                    <p role="alert" className="mb-5 rounded-xl bg-red-50 p-3 text-sm text-red-800">
                        {error || form.errors.full_name || form.errors.pin}
                    </p>
                )}
                {confirm && (
                    <div
                        role="dialog"
                        aria-modal="true"
                        aria-labelledby="device-confirm-title"
                        className="mb-6 rounded-2xl border border-amber-300 bg-amber-50 p-5"
                    >
                        <h2 id="device-confirm-title" className="font-bold text-amber-950">
                            Perangkat lain terdeteksi
                        </h2>
                        <p className="mt-2 text-sm text-amber-900">
                            Akun ini masih aktif di perangkat lain. Jika dilanjutkan, sesi di perangkat sebelumnya akan
                            keluar.
                        </p>
                        <div className="mt-4 flex flex-wrap justify-end gap-3">
                            <a
                                href={`/auth/login.php?unit=${encodeURIComponent(unit)}`}
                                className="rounded-lg border border-slate-300 bg-white px-4 py-2 text-sm font-semibold"
                            >
                                Batal
                            </a>
                            <button
                                type="button"
                                onClick={() =>
                                    router.post('/auth/login_process.php', { force_login: '1', login_unit: unit })
                                }
                                className="rounded-lg bg-amber-600 px-4 py-2 text-sm font-bold text-white"
                            >
                                Lanjutkan di perangkat ini
                            </button>
                        </div>
                    </div>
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
                {!showRegister ? (
                    <p className="mt-5 text-center text-sm text-slate-600">
                        Belum punya akun?{' '}
                        <button
                            type="button"
                            onClick={() => setShowRegister(true)}
                            className="font-semibold text-sky-700"
                        >
                            Daftar pegawai
                        </button>
                    </p>
                ) : (
                    <form onSubmit={submitRegistration} className="mt-8 space-y-4 border-t border-slate-200 pt-6">
                        <div>
                            <h2 className="text-xl font-bold">Daftar pegawai</h2>
                            <p className="mt-1 text-sm text-slate-600">
                                Akun baru perlu diverifikasi dan diaktifkan manager.
                            </p>
                        </div>
                        {(error || Object.values(registration.errors)[0]) && (
                            <p role="alert" className="rounded-xl bg-red-50 p-3 text-sm text-red-800">
                                {error || Object.values(registration.errors)[0]}
                            </p>
                        )}
                        <label className="block text-sm font-semibold">
                            Nama lengkap
                            <input
                                required
                                maxLength={100}
                                autoComplete="name"
                                value={registration.data.full_name}
                                onChange={(event) => registration.setData('full_name', event.target.value)}
                                className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                            />
                        </label>
                        <div className="grid grid-cols-2 gap-3">
                            <label className="block text-sm font-semibold">
                                PIN 4 digit
                                <input
                                    required
                                    type="password"
                                    inputMode="numeric"
                                    pattern="[0-9]{4}"
                                    maxLength={4}
                                    value={registration.data.pin}
                                    onChange={(event) => registration.setData('pin', event.target.value)}
                                    className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                                />
                            </label>
                            <label className="block text-sm font-semibold">
                                Batch 1–26
                                <input
                                    required
                                    type="number"
                                    min="1"
                                    max="26"
                                    value={registration.data.batch}
                                    onChange={(event) => registration.setData('batch', event.target.value)}
                                    className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                                />
                            </label>
                        </div>
                        <label className="block text-sm font-semibold">
                            Unit
                            <select
                                required
                                value={registration.data.unit_code}
                                onChange={(event) => registration.setData('unit_code', event.target.value)}
                                className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                            >
                                <option value="roxwood">Roxwood</option>
                                <option value="alta">Alta</option>
                            </select>
                        </label>
                        <label className="block text-sm font-semibold">
                            Citizen ID
                            <input
                                required
                                maxLength={30}
                                value={registration.data.citizen_id}
                                onChange={(event) => registration.setData('citizen_id', event.target.value)}
                                className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                            />
                        </label>
                        <div className="grid grid-cols-2 gap-3">
                            <label className="block text-sm font-semibold">
                                No HP IC
                                <input
                                    required
                                    maxLength={20}
                                    value={registration.data.no_hp_ic}
                                    onChange={(event) => registration.setData('no_hp_ic', event.target.value)}
                                    className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                                />
                            </label>
                            <label className="block text-sm font-semibold">
                                Jenis kelamin
                                <select
                                    required
                                    value={registration.data.jenis_kelamin}
                                    onChange={(event) => registration.setData('jenis_kelamin', event.target.value)}
                                    className="mt-1 w-full rounded-xl border border-slate-300 px-3 py-2 font-normal"
                                >
                                    <option value="">Pilih</option>
                                    <option value="Laki-laki">Laki-laki</option>
                                    <option value="Perempuan">Perempuan</option>
                                </select>
                            </label>
                        </div>
                        <p className="text-sm font-semibold">Dokumen JPG atau PNG (maks. 1 MB per file)</p>
                        {(
                            [
                                ['file_ktp', 'KTP'],
                                ['file_skb', 'SKB'],
                                ['file_sim', 'SIM'],
                                ['file_kta', 'KTA'],
                                ['sertifikat_heli', 'Sertifikat Heli'],
                                ['sertifikat_operasi', 'Sertifikat Operasi'],
                            ] as const
                        ).map(([field, label]) => (
                            <label key={field} className="block text-sm">
                                {label}
                                {registration.data.unit_code === 'roxwood' &&
                                (field === 'file_ktp' || field === 'file_skb')
                                    ? ' (wajib)'
                                    : ''}
                                <input
                                    type="file"
                                    accept="image/jpeg,image/png"
                                    required={
                                        registration.data.unit_code === 'roxwood' &&
                                        (field === 'file_ktp' || field === 'file_skb')
                                    }
                                    onChange={(event) => registration.setData(field, event.target.files?.[0] ?? null)}
                                    className="mt-1 block w-full text-sm"
                                />
                            </label>
                        ))}
                        <div className="space-y-3 border-t border-slate-200 pt-4">
                            <p className="text-sm font-semibold">Dokumen lainnya (opsional)</p>
                            {registration.data.academy_doc_name.map((name, index) => (
                                <div key={index} className="space-y-2 rounded-xl bg-slate-50 p-3">
                                    <input
                                        aria-label="Nama dokumen lainnya"
                                        maxLength={100}
                                        placeholder="Nama dokumen"
                                        value={name}
                                        onChange={(event) => setDoc(index, 'academy_doc_name', event.target.value)}
                                        className="w-full rounded-lg border border-slate-300 px-3 py-2"
                                    />
                                    <input
                                        aria-label="File dokumen lainnya"
                                        type="file"
                                        accept="image/jpeg,image/png"
                                        onChange={(event) =>
                                            setDoc(index, 'academy_doc_file', event.target.files?.[0] ?? null)
                                        }
                                        className="block w-full text-sm"
                                    />
                                </div>
                            ))}
                            {registration.data.academy_doc_name.length < 10 && (
                                <button
                                    type="button"
                                    onClick={() => {
                                        registration.setData('academy_doc_name', [
                                            ...registration.data.academy_doc_name,
                                            '',
                                        ]);
                                        registration.setData('academy_doc_file', [
                                            ...registration.data.academy_doc_file,
                                            null,
                                        ]);
                                    }}
                                    className="text-sm font-semibold text-sky-700"
                                >
                                    + Tambah file lainnya
                                </button>
                            )}
                        </div>
                        <button
                            disabled={registration.processing}
                            className="w-full rounded-xl bg-emerald-700 px-4 py-3 font-bold text-white disabled:opacity-60"
                        >
                            {registration.processing ? 'Menyimpan…' : 'Daftar'}
                        </button>
                        <button
                            type="button"
                            onClick={() => setShowRegister(false)}
                            className="w-full text-sm font-semibold text-sky-700"
                        >
                            Kembali ke login
                        </button>
                    </form>
                )}
            </section>
        </main>
    );
}
