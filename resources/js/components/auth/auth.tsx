import { HospitalPicker, useHospital } from '@/components/hospital';
import { Checkbox } from '@/components/ui/checkbox';
import * as React from 'react';
import { Eye, EyeOff, Plus, Trash2 } from 'lucide-react';
import { Head, router, usePage } from '@inertiajs/react';

import { FileUploadCompact } from '@/components/examples/c-file-upload-3';
import { Frame, FrameDescription, FramePanel, FrameTitle } from '@/components/reui/frame';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from '@/components/ui/input-group';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import type { FileWithPreview } from '@/hooks/use-file-upload';

import { AuthLogo } from './auth-logo';

type AuthMode = 'login' | 'register';
type FormSubmitHandler = NonNullable<React.ComponentProps<'form'>['onSubmit']>;
type FormSubmitEvent = Parameters<FormSubmitHandler>[0];

type DocKey = 'ktp' | 'skb' | 'sim' | 'kta' | 'heli' | 'operasi';

type OtherDocRow = {
    id: string;
    name: string;
    files: FileWithPreview[];
};

const SUPPORTING_DOCS: { key: DocKey; label: string; required: boolean }[] = [
    { key: 'ktp', label: 'Upload KTP', required: true },
    { key: 'skb', label: 'Upload SKB', required: true },
    { key: 'sim', label: 'Upload SIM', required: false },
    { key: 'kta', label: 'Upload KTA', required: false },
    { key: 'heli', label: 'Sertifikat Heli', required: false },
    { key: 'operasi', label: 'Sertifikat Operasi', required: false },
];

const GENDER_OPTIONS = [
    { value: 'Laki-laki', label: 'Laki-laki' },
    { value: 'Perempuan', label: 'Perempuan' },
];

function sanitizePin(value: string): string {
    return value.replace(/\D/g, '').slice(0, 4);
}

function firstFormError(errors: Record<string, string>): string | undefined {
    return Object.values(errors).find((error) => typeof error === 'string');
}

export function Auth() {
    const { props: { status, auth_error }, url } = usePage<{ status?: string; auth_error?: string }>();
    const loginUnit = useHospital();
    const [mode, setMode] = React.useState<AuthMode>(url.includes('register=1') ? 'register' : 'login');
    const [isTransitioning, setIsTransitioning] = React.useState(false);

    // Login state
    const [loginName, setLoginName] = React.useState('');
    const [loginPin, setLoginPin] = React.useState('');
    const [showLoginPin, setShowLoginPin] = React.useState(false);
    const [needsDeviceConfirmation, setNeedsDeviceConfirmation] = React.useState(false);
    const [confirmDevice, setConfirmDevice] = React.useState(false);
    const [showPinHelp, setShowPinHelp] = React.useState(false);

    // Register state
    const [registerName, setRegisterName] = React.useState('');
    const [registerPin, setRegisterPin] = React.useState('');
    const [showRegisterPin, setShowRegisterPin] = React.useState(false);
    const [batch, setBatch] = React.useState('');
    const unit = loginUnit;
    const [citizenId, setCitizenId] = React.useState('');
    const [noHpIc, setNoHpIc] = React.useState('');
    const [gender, setGender] = React.useState<string | null>(null);
    const [docFiles, setDocFiles] = React.useState<Partial<Record<DocKey, FileWithPreview[]>>>({});
    const [otherDocs, setOtherDocs] = React.useState<OtherDocRow[]>([{ id: 'other-0', name: '', files: [] }]);
    const [formMessage, setFormMessage] = React.useState('');
    const [isSubmitting, setIsSubmitting] = React.useState(false);

    const switchTimerRef = React.useRef<number | null>(null);
    const nextOtherIdRef = React.useRef(1);

    React.useEffect(() => {
        return () => {
            if (switchTimerRef.current !== null) {
                window.clearTimeout(switchTimerRef.current);
            }
        };
    }, []);

    function switchMode(nextMode: AuthMode) {
        if (nextMode === mode) return;
        if (switchTimerRef.current !== null) {
            window.clearTimeout(switchTimerRef.current);
        }
        setIsTransitioning(true);
        switchTimerRef.current = window.setTimeout(() => {
            setMode(nextMode);
            setIsTransitioning(false);
        }, 160);
    }

    function handleSubmit(event: FormSubmitEvent) {
        event.preventDefault();
        setFormMessage('');
        setIsSubmitting(true);

        if (isLogin) {
            router.post('/login', { full_name: loginName, pin: loginPin, confirm_device: confirmDevice }, {
                onError: (errors) => {
                    setNeedsDeviceConfirmation(Boolean(errors.confirm_device));
                    setFormMessage(firstFormError(errors) ?? 'Gagal masuk. Periksa data Anda.');
                },
                onFinish: () => setIsSubmitting(false),
            });
            return;
        }

        const data = new FormData();
        data.set('full_name', registerName);
        data.set('pin', registerPin);
        data.set('batch', batch);
        data.set('unit_code', unit ?? '');
        data.set('citizen_id', citizenId);
        data.set('no_hp_ic', noHpIc);
        data.set('jenis_kelamin', gender ?? '');
        const fileFields: Record<DocKey, string> = {
            ktp: 'file_ktp', skb: 'file_skb', sim: 'file_sim', kta: 'file_kta',
            heli: 'sertifikat_heli', operasi: 'sertifikat_operasi',
        };
        for (const [key, field] of Object.entries(fileFields) as [DocKey, string][]) {
            const file = docFiles[key]?.[0]?.file;
            if (file instanceof File) data.set(field, file);
        }
        for (const row of otherDocs) {
            const file = row.files[0]?.file;
            if (file instanceof File) {
                data.append('other_doc_names[]', row.name.trim() || 'File Lainnya');
                data.append('other_doc_files[]', file);
            }
        }

        router.post('/register', data, {
            forceFormData: true,
            onError: (errors) => setFormMessage(firstFormError(errors) ?? 'Pendaftaran gagal. Periksa data dan dokumen.'),
            onFinish: () => setIsSubmitting(false),
        });
    }

    function addOtherDocRow() {
        const id = `other-${nextOtherIdRef.current++}`;
        setOtherDocs((prev) => [...prev, { id, name: '', files: [] }]);
    }

    function removeOtherDocRow(id: string) {
        setOtherDocs((prev) => (prev.length > 1 ? prev.filter((row) => row.id !== id) : prev));
    }

    const isLogin = mode === 'login';

    return (
        <div className="relative flex min-h-svh w-full min-w-full flex-col">
            <div className="flex w-full min-w-full flex-1 items-center justify-center px-4 py-8 sm:px-6 sm:py-10 lg:px-10">
                <div
                    className={`mx-auto flex w-full flex-col gap-4 transition-[max-width] duration-300 ease-out ${
                        isLogin ? 'max-w-[28rem]' : 'max-w-[56rem]'
                    }`}
                >
                    <Frame spacing="lg" className="w-full">
                        <FramePanel className="overflow-hidden px-6 py-8 sm:px-10 sm:py-10">
                            <div
                                className={`space-y-7 transition-all duration-200 ease-out sm:space-y-8 ${
                                    isTransitioning ? 'translate-y-1 opacity-0' : 'translate-y-0 opacity-100'
                                }`}
                            >
                                <div className="flex flex-col items-center gap-3 pt-1 text-center">
                                    <AuthLogo unit={loginUnit} />
                                    <Head title={`${isLogin ? 'Sign in' : 'Daftar akun'} · ${loginUnit === 'alta' ? 'Alta' : 'Roxwood'}`} />
                                    <HospitalPicker destination={isLogin ? 'login' : 'register'} />
                                    <div className="space-y-0.5">
                                        <p className="text-foreground text-base font-semibold tracking-tight">
                                            {loginUnit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'}
                                        </p>
                                        <p className="text-muted-foreground text-xs">Emergency Medical System</p>
                                    </div>
                                </div>

                                <div className={isLogin ? 'text-center' : 'text-left'}>
                                    <FrameTitle className="text-xl tracking-tight sm:text-2xl">
                                        {isLogin ? 'Sign in' : 'Daftar'}
                                    </FrameTitle>
                                    <FrameDescription className="mt-1 text-sm text-pretty">
                                        {isLogin
                                            ? 'Gunakan nama lengkap dan PIN 4 digit.'
                                            : 'Lengkapi data dan unggah lampiran pendukung.'}
                                    </FrameDescription>
                                </div>

                                {(formMessage || auth_error || status) && (
                                    <p role={formMessage || auth_error ? 'alert' : 'status'} className={formMessage || auth_error ? 'text-destructive text-sm' : 'text-sm text-green-700'} aria-live="polite">
                                        {formMessage || auth_error || status}
                                    </p>
                                )}

                                {isLogin ? (
                                    <>
                                        <form key="login-form" className="flex flex-col gap-5" onSubmit={handleSubmit}>
                                            <FieldGroup className="gap-4">
                                                <Field className="gap-2">
                                                    <FieldLabel htmlFor="auth-login-name">Nama Lengkap</FieldLabel>
                                                    <Input
                                                        id="auth-login-name"
                                                        type="text"
                                                        autoComplete="name"
                                                        placeholder="Nama Lengkap"
                                                        value={loginName}
                                                        onChange={(e) => { setLoginName(e.target.value); setNeedsDeviceConfirmation(false); setConfirmDevice(false); }}
                                                    />
                                                </Field>

                                                <Field className="gap-2">
                                                    <div className="flex items-center justify-between gap-3">
                                                        <FieldLabel htmlFor="auth-login-pin">PIN</FieldLabel>
                                                        <Button
                                                            type="button"
                                                            variant="link"
                                                            className="text-muted-foreground hover:text-foreground h-auto p-0 text-xs font-normal"
                                                            aria-expanded={showPinHelp}
                                                            onClick={() => setShowPinHelp((value) => !value)}
                                                        >
                                                            Forgot PIN?
                                                        </Button>
                                                    </div>
                                                    {showPinHelp && (
                                                        <p className="text-muted-foreground text-xs" role="status">
                                                            Hubungi administrator untuk mengatur ulang PIN akun Anda.
                                                        </p>
                                                    )}

                                                    <InputGroup className="w-full">
                                                        <InputGroupInput
                                                            id="auth-login-pin"
                                                            type={showLoginPin ? 'text' : 'password'}
                                                            inputMode="numeric"
                                                            maxLength={4}
                                                            pattern="[0-9]{1,4}"
                                                            autoComplete="current-password"
                                                            placeholder="Angka maximal 4 angka"
                                                            value={loginPin}
                                                            onChange={(e) => { setLoginPin(sanitizePin(e.target.value)); setNeedsDeviceConfirmation(false); setConfirmDevice(false); }}
                                                        />
                                                        <InputGroupAddon align="inline-end">
                                                            <InputGroupButton
                                                                type="button"
                                                                size="icon-xs"
                                                                className="text-muted-foreground hover:text-foreground"
                                                                aria-label={showLoginPin ? 'Hide PIN' : 'Show PIN'}
                                                                aria-pressed={showLoginPin}
                                                                onClick={() => setShowLoginPin((value) => !value)}
                                                            >
                                                                {showLoginPin ? (
                                                                    <EyeOff aria-hidden="true" className="size-4" />
                                                                ) : (
                                                                    <Eye aria-hidden="true" className="size-4" />
                                                                )}
                                                            </InputGroupButton>
                                                        </InputGroupAddon>
                                                    </InputGroup>
                                                </Field>
                                            </FieldGroup>

                                            {needsDeviceConfirmation && <label className="flex items-start gap-2 text-sm">
                                                <Checkbox  required checked={confirmDevice} onCheckedChange={e => setConfirmDevice(e)} />
                                                <span>Akhiri sesi perangkat lain dan masuk di perangkat ini.</span>
                                            </label>}
                                            <Button type="submit" className="w-full" disabled={isSubmitting}>
                                                Sign in
                                            </Button>
                                        </form>

                                    </>
                                ) : (
                                    <form key="register-form" className="flex flex-col gap-6" onSubmit={handleSubmit}>
                                        <div className="grid gap-6 md:grid-cols-2">
                                            {/* Left Column */}
                                            <FieldGroup className="gap-4">
                                                <Field className="gap-2">
                                                    <FieldLabel htmlFor="auth-register-name">Nama Lengkap</FieldLabel>
                                                    <Input
                                                        id="auth-register-name"
                                                        type="text"
                                                        autoComplete="name"
                                                        placeholder="Contoh: Michael Moore"
                                                        value={registerName}
                                                        onChange={(e) => setRegisterName(e.target.value)}
                                                        required
                                                    />
                                                </Field>

                                                <Field className="gap-2">
                                                    <FieldLabel htmlFor="auth-register-pin">PIN</FieldLabel>
                                                    <InputGroup className="w-full">
                                                        <InputGroupInput
                                                            id="auth-register-pin"
                                                            type={showRegisterPin ? 'text' : 'password'}
                                                            inputMode="numeric"
                                                            maxLength={4}
                                                            pattern="[0-9]{1,4}"
                                                            autoComplete="new-password"
                                                            placeholder="Angka maximal 4 angka"
                                                            value={registerPin}
                                                            onChange={(e) =>
                                                                setRegisterPin(sanitizePin(e.target.value))
                                                            }
                                                            required
                                                        />
                                                        <InputGroupAddon align="inline-end">
                                                            <InputGroupButton
                                                                type="button"
                                                                size="icon-xs"
                                                                className="text-muted-foreground hover:text-foreground"
                                                                aria-label={showRegisterPin ? 'Hide PIN' : 'Show PIN'}
                                                                aria-pressed={showRegisterPin}
                                                                onClick={() => setShowRegisterPin((value) => !value)}
                                                            >
                                                                {showRegisterPin ? (
                                                                    <EyeOff aria-hidden="true" className="size-4" />
                                                                ) : (
                                                                    <Eye aria-hidden="true" className="size-4" />
                                                                )}
                                                            </InputGroupButton>
                                                        </InputGroupAddon>
                                                    </InputGroup>
                                                </Field>

                                                <Field className="gap-2">
                                                    <FieldLabel htmlFor="auth-register-batch">Batch</FieldLabel>
                                                    <Input
                                                        id="auth-register-batch"
                                                        type="number"
                                                        min={1}
                                                        max={26}
                                                        placeholder="Contoh: 3"
                                                        value={batch}
                                                        onChange={(e) => setBatch(e.target.value)}
                                                        required
                                                    />
                                                </Field>



                                                <Field className="gap-2">
                                                    <FieldLabel htmlFor="auth-register-role">Role</FieldLabel>
                                                    <Input id="auth-register-role" type="text" value="Staff" disabled />
                                                </Field>
                                            </FieldGroup>

                                            {/* Right Column: Data Pribadi */}
                                            <div className="space-y-4">
                                                <p className="text-foreground text-sm font-semibold">Data Pribadi</p>

                                                <FieldGroup className="gap-4">
                                                    <Field className="gap-2">
                                                        <FieldLabel htmlFor="auth-register-citizen-id">
                                                            Citizen ID
                                                        </FieldLabel>
                                                        <Input
                                                            id="auth-register-citizen-id"
                                                            type="text"
                                                            placeholder="Contoh: RH39IQLC"
                                                            value={citizenId}
                                                            onChange={(e) => setCitizenId(e.target.value)}
                                                            required
                                                        />
                                                    </Field>

                                                    <Field className="gap-2">
                                                        <FieldLabel htmlFor="auth-register-phone">No HP IC</FieldLabel>
                                                        <Input
                                                            id="auth-register-phone"
                                                            type="number"
                                                            inputMode="numeric"
                                                            placeholder="Contoh: 5523244"
                                                            value={noHpIc}
                                                            onChange={(e) => setNoHpIc(e.target.value)}
                                                            required
                                                        />
                                                    </Field>

                                                    <Field className="gap-2">
                                                        <FieldLabel htmlFor="auth-register-gender">
                                                            Jenis Kelamin
                                                        </FieldLabel>
                                                        <Select value={gender} onValueChange={setGender}>
                                                            <SelectTrigger id="auth-register-gender" className="w-full">
                                                                <SelectValue placeholder="-- Pilih Jenis Kelamin --" />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {GENDER_OPTIONS.map((item) => (
                                                                    <SelectItem key={item.value} value={item.value}>
                                                                        {item.label}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    </Field>
                                                </FieldGroup>
                                            </div>
                                        </div>

                                        {/* Dokumen Pendukung */}
                                        <div className="space-y-3">
                                            <p className="text-foreground text-sm font-semibold">Dokumen Pendukung</p>

                                            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                                                {SUPPORTING_DOCS.map((doc) => (
                                                    <div
                                                        key={doc.key}
                                                        className="border-border bg-muted/30 flex flex-col gap-3 rounded-xl border p-3.5"
                                                    >
                                                        <div className="flex items-center justify-between gap-2">
                                                            <span className="text-foreground text-xs font-semibold">
                                                                {doc.label}
                                                            </span>
                                                            <Badge variant={doc.required ? 'default' : 'secondary'}>
                                                                {doc.required ? 'Wajib' : 'Opsional'}
                                                            </Badge>
                                                        </div>

                                                        <FileUploadCompact
                                                            maxFiles={1}
                                                            multiple={false}
                                                            accept="image/png,image/jpeg,image/jpg"
                                                            buttonLabel="Pilih file"
                                                            emptyText="PNG atau JPG"
                                                            onFilesChange={(files) =>
                                                                setDocFiles((prev) => ({
                                                                    ...prev,
                                                                    [doc.key]: files,
                                                                }))
                                                            }
                                                        />
                                                    </div>
                                                ))}
                                            </div>
                                        </div>

                                        {/* File Lainnya */}
                                        <div className="border-border bg-muted/30 space-y-4 rounded-xl border p-4">
                                            <div className="space-y-0.5">
                                                <p className="text-foreground text-sm font-semibold">File Lainnya</p>
                                                <p className="text-muted-foreground text-xs">
                                                    Nama dokumen diisi sendiri. Bisa tambah beberapa file seperti di
                                                    Setting Akun.
                                                </p>
                                            </div>

                                            <div className="space-y-4">
                                                {otherDocs.map((row, index) => (
                                                    <div
                                                        key={row.id}
                                                        className="grid items-end gap-3 md:grid-cols-[1fr_1fr_auto]"
                                                    >
                                                        <Field className="gap-1.5">
                                                            <FieldLabel htmlFor={`other-doc-name-${row.id}`}>
                                                                Nama File Lainnya
                                                            </FieldLabel>
                                                            <Input
                                                                id={`other-doc-name-${row.id}`}
                                                                type="text"
                                                                placeholder="Contoh: Surat Kontrak Kerja atau Dokumen Pendukung"
                                                                value={row.name}
                                                                onChange={(e) => {
                                                                    const value = e.target.value;
                                                                    setOtherDocs((prev) =>
                                                                        prev.map((item) =>
                                                                            item.id === row.id
                                                                                ? { ...item, name: value }
                                                                                : item,
                                                                        ),
                                                                    );
                                                                }}
                                                            />
                                                        </Field>

                                                        <Field className="gap-1.5">
                                                            <FieldLabel>File</FieldLabel>
                                                            <FileUploadCompact
                                                                maxFiles={1}
                                                                multiple={false}
                                                                accept="image/png,image/jpeg,image/jpg"
                                                                buttonLabel="Pilih file"
                                                                emptyText="PNG atau JPG"
                                                                onFilesChange={(files) => {
                                                                    setOtherDocs((prev) =>
                                                                        prev.map((item) =>
                                                                            item.id === row.id
                                                                                ? { ...item, files }
                                                                                : item,
                                                                        ),
                                                                    );
                                                                }}
                                                            />
                                                        </Field>

                                                        {otherDocs.length > 1 && (
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon"
                                                                aria-label={`Hapus file lainnya ${index + 1}`}
                                                                onClick={() => removeOtherDocRow(row.id)}
                                                            >
                                                                <Trash2 className="size-4" />
                                                            </Button>
                                                        )}
                                                    </div>
                                                ))}
                                            </div>

                                            <div className="flex justify-end">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    disabled={otherDocs.length >= 10}
                                                    onClick={addOtherDocRow}
                                                >
                                                    <Plus className="size-4" />
                                                    Tambah File Lainnya
                                                </Button>
                                            </div>
                                        </div>

                                        <Button type="submit" className="w-full" disabled={isSubmitting}>
                                            <Plus className="size-4" />
                                            Daftar
                                        </Button>
                                    </form>
                                )}
                            </div>
                        </FramePanel>
                    </Frame>

                    <p className="text-muted-foreground text-center text-sm">
                        {isLogin ? (
                            <>
                                Belum punya akun?{' '}
                                <Button
                                    type="button"
                                    variant="link"
                                    onClick={() => switchMode('register')}
                                    className="text-primary hover:text-primary h-auto cursor-pointer p-0 underline-offset-4 hover:underline"
                                >
                                    Daftar
                                </Button>
                            </>
                        ) : (
                            <>
                                Sudah punya akun?{' '}
                                <Button
                                    type="button"
                                    variant="link"
                                    onClick={() => switchMode('login')}
                                    className="text-primary hover:text-primary h-auto cursor-pointer p-0 underline-offset-4 hover:underline"
                                >
                                    Masuk
                                </Button>
                            </>
                        )}
                    </p>
                </div>
            </div>
        </div>
    );
}
