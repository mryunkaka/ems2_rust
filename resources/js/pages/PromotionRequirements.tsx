import { HospitalName } from '@/components/hospital';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { GraduationCap, Save } from 'lucide-react';
import { type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Requirement = {
    from_position: string; to_position: string; min_days_since_join: number | null; min_operations: number | null;
    operation_type: string | null; operation_role: string | null;
    min_operations_minor: number | null; min_operations_major: number | null;
    dpjp_minor: boolean; dpjp_major: boolean; required_documents: string[]; notes: string | null;
};
type Props = { requirements: Requirement[]; can_manage: boolean };
const positions: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Assistant',
    general_practitioner: 'General Practitioner', specialist: 'Specialist',
};
const documents = [
    ['sertifikat_medical_class', 'Sertifikat Medical Class'],
    ['sertifikat_operasi_minor', 'Sertifikat Operasi Minor'],
    ['sertifikat_operasi_plastik_basic', 'Sertifikat Operasi Plastik Basic'],
] as const;
const numbers = [
    ['min_days_since_join', 'Minimal Hari Bergabung'], ['min_operations_minor', 'Minimal Operasi Minor'],
    ['min_operations_major', 'Minimal Operasi Mayor'],
] as const;

export default function PromotionRequirements({ requirements, can_manage }: Props) {
    const form = useForm({ requirements });
    const { status } = usePage<{ status?: string }>().props;
    function change(index: number, patch: Partial<Requirement>) {
        form.setData('requirements', form.data.requirements.map((item, i) => i === index ? { ...item, ...patch } : item));
    }
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post('/dashboard/promotion-requirements', { preserveScroll: true });
    }
    const errors = form.errors as Record<string, string>;
    return <>
        <Head title="Promotion Requirements" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="space-y-1">
                    <p className="text-muted-foreground flex items-center gap-2 text-sm"><GraduationCap className="size-4" /> <HospitalName /> Hospital</p>
                    <h1 className="text-2xl font-semibold tracking-tight">Promotion Requirements</h1>
                    <p className="text-muted-foreground text-sm">Atur persyaratan kenaikan jabatan setiap jenjang medis.</p>
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                <p className="bg-muted rounded-lg p-3 text-sm">Perubahan berlaku untuk pengajuan berikutnya. Catatan dan batas yang tercatat pada pengajuan lama tetap disimpan.</p>
                <form onSubmit={submit} className="space-y-4">
                    <div className="grid gap-4 xl:grid-cols-2">
                        {form.data.requirements.map((item, index) => <Card key={item.from_position}>
                            <div className="px-6"><h2 className="font-semibold">{positions[item.from_position] ?? item.from_position} → {positions[item.to_position] ?? item.to_position}</h2></div>
                            <CardContent className="space-y-4">
                                {numbers.map(([key, label]) => <label key={key} className="grid gap-1.5 text-sm font-medium">{label}
                                    <Input type="number" min={0} max={100000} disabled={!can_manage} value={item[key] ?? ''}
                                        onChange={(e) => change(index, { [key]: e.target.value === '' ? null : Number(e.target.value) })} />
                                    {errors[`requirements.${index}.${key}`] && <span className="text-destructive">{errors[`requirements.${index}.${key}`]}</span>}
                                </label>)}
                                <details className="space-y-3 text-sm">
                                    <summary className="cursor-pointer font-medium">Pengaturan Operasi Tambahan</summary>
                                    <label className="grid gap-1.5">Minimal Operasi Umum
                                        <Input type="number" min={0} max={100000} disabled={!can_manage} value={item.min_operations ?? ''}
                                            onChange={e => change(index, { min_operations: e.target.value === '' ? null : Number(e.target.value) })} />
                                    </label>
                                    <label className="grid gap-1.5">Jenis Operasi
                                        <FormSelect className={nativeSelectClass()} disabled={!can_manage} value={item.operation_type ?? ''}
                                            onValueChange={selectedValue => change(index, { operation_type: selectedValue || null })}>
                                            <option value="">Semua</option><option value="minor">Minor</option><option value="major">Mayor</option>
                                        </FormSelect>
                                    </label>
                                </details>
                                <fieldset className="space-y-2"><legend className="mb-2 text-sm font-medium">Wajib DPJP</legend>
                                    {([['dpjp_minor', 'Operasi Minor'], ['dpjp_major', 'Operasi Mayor']] as const).map(([key, label]) =>
                                        <label key={key} className="flex items-center gap-2 text-sm"><Checkbox  disabled={!can_manage} checked={item[key]}
                                            onCheckedChange={(e) => change(index, { [key]: e })} /> {label}</label>)}
                                </fieldset>
                                <fieldset className="space-y-2"><legend className="mb-2 text-sm font-medium">Dokumen Wajib</legend>
                                    {documents.map(([key, label]) => <label key={key} className="flex items-center gap-2 text-sm">
                                        <Checkbox  disabled={!can_manage} checked={item.required_documents.includes(key)}
                                            onCheckedChange={(e) => change(index, { required_documents: e ? [...item.required_documents, key] : item.required_documents.filter((d) => d !== key) })} /> {label}
                                    </label>)}
                                </fieldset>
                                <label className="grid gap-1.5 text-sm font-medium">Catatan
                                    <Textarea disabled={!can_manage} value={item.notes ?? ''} onChange={(e) => change(index, { notes: e.target.value })} />
                                </label>
                            </CardContent>
                        </Card>)}
                    </div>
                    {errors.requirements && <p role="alert" className="text-destructive text-sm">{errors.requirements}</p>}
                    {can_manage && <Button type="submit" disabled={form.processing}><Save className="size-4" /> Simpan Persyaratan</Button>}
                </form>
            </main>
        </AppShell>
    </>;
}
