import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, useForm, usePage } from '@inertiajs/react';
import { GraduationCap, Save } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { Autocomplete, AutocompleteContent, AutocompleteEmpty, AutocompleteInput, AutocompleteItem, AutocompleteList } from '@/components/reui/autocomplete';
import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Medic = { id: number; name: string; position: string | null };
type Training = {
    code: string; user_name: string; position: string | null; training_name: string; provider_name: string | null;
    category: string; certificate_number: string | null; start_date: string; end_date: string | null;
    status: string; notes: string | null;
};
type Props = { trainings: Training[]; medics: Medic[]; can_manage: boolean };
const statuses = ['planned', 'ongoing', 'completed', 'expired'] as const;
const empty = { user_id: 0, training_name: '', provider_name: '', category: '', certificate_number: '',
    start_date: '', end_date: '', status: 'planned', notes: '' };

const columns = {
    code: (t: Training) => t.code,
    user: (t: Training) => t.user_name,
    training: (t: Training) => [t.training_name, t.provider_name, t.category, t.certificate_number].join(' '),
    period: (t: Training) => t.start_date,
    status: (t: Training) => t.status,
    notes: (t: Training) => t.notes,
};
const headings = [['code', 'Kode'], ['user', 'Tenaga Medis'], ['training', 'Pelatihan'],
    ['period', 'Periode'], ['status', 'Status'], ['notes', 'Catatan']] as const;

export default function SpecialistTraining({ trainings, medics, can_manage }: Props) {
    const form = useForm({ ...empty });
    const [medic, setMedic] = useState('');
    const { status } = usePage<{ status?: string }>().props;
    const [pickerOpen, setPickerOpen] = useState(false);
    const [search, setSearch] = useState('');
    const filtered = trainings.filter(t => Object.values(t).some(value =>
        String(value ?? '').toLocaleLowerCase('id').includes(search.trim().toLocaleLowerCase('id'))));
    const table = useTableView(filtered, columns, 10);
    const medicLabel = (m: Medic) => `${m.name} (#${m.id})`;
    const matches = medics.filter(m => medicLabel(m).toLocaleLowerCase('id').includes(medic.toLocaleLowerCase('id'))).slice(0, 30);
    function selectMedic(m: Medic) {
        setMedic(medicLabel(m));
        form.setData('user_id', m.id);
        setPickerOpen(false);
    }
    function submit(e: FormEvent) {
        e.preventDefault();
        form.transform(data => ({ ...data, end_date: data.end_date || null }));
        form.post('/dashboard/specialist-training', { preserveScroll: true, onSuccess: () => { form.reset(); setMedic(''); } });
    }
    const fields = [
        ['training_name', 'Nama Pelatihan'], ['provider_name', 'Penyelenggara'], ['category', 'Kategori'],
        ['certificate_number', 'No. Sertifikat'], ['start_date', 'Mulai'], ['end_date', 'Selesai'],
    ] as const;
    return <><Head title="Specialist Training" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">Specialist Training</h1>
                <p className="text-muted-foreground text-sm">Pemantauan pelatihan, sertifikasi, dan kompetensi tenaga spesialis.</p></header>
            {status && <p role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-emerald-800">{status}</p>}
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                {['Total', 'Selesai', 'Berjalan', 'Kedaluwarsa'].map((label, i) => <Card key={label}><CardContent>
                    <p className="text-muted-foreground text-sm">{label}</p>
                    <p className="text-2xl font-semibold">{i === 0 ? trainings.length : trainings.filter(t => t.status === ['','completed','ongoing','expired'][i]).length}</p>
                </CardContent></Card>)}
            </div>
            {can_manage && <Card><CardContent>
                <h2 className="mb-1 flex items-center gap-2 font-semibold"><GraduationCap className="size-5" /> Input Pelatihan Baru</h2>
                <p className="text-muted-foreground mb-4 text-sm">Simpan riwayat pelatihan dan sertifikat medis spesialis.</p>
                <form onSubmit={submit} className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                    <div className="grid gap-1.5 text-sm font-medium"><label htmlFor="training-medic">Tenaga Medis</label>
                        <Autocomplete items={matches} value={medic} open={pickerOpen} onOpenChange={setPickerOpen}
                            itemToStringValue={medicLabel} filter={null}
                            onValueChange={(value, details) => {
                                if (details.reason === 'input-change') {
                                    setMedic(value);
                                    form.setData('user_id', 0);
                                    setPickerOpen(true);
                                }
                                if (details.reason === 'item-press') {
                                    const selected = matches.find(m => medicLabel(m) === value);
                                    if (selected) selectMedic(selected);
                                }
                            }}>
                            <AutocompleteInput id="training-medic" placeholder="Ketik nama tenaga medis" autoComplete="off"
                                onFocus={() => setPickerOpen(true)} onClick={() => setPickerOpen(true)} />
                            <AutocompleteContent><AutocompleteEmpty>Tidak ada nama yang cocok.</AutocompleteEmpty>
                                <AutocompleteList>{matches.map(m => <AutocompleteItem key={m.id} value={m} onClick={() => selectMedic(m)}>
                                    {m.name} · {m.position ?? '—'}
                                </AutocompleteItem>)}</AutocompleteList>
                            </AutocompleteContent>
                        </Autocomplete>
                        {form.errors.user_id && <span className="text-destructive">{form.errors.user_id}</span>}
                    </div>
                    {fields.map(([key, label]) => <label key={key} className="grid gap-1.5 text-sm font-medium">{label}
                        <Input type={key.endsWith('_date') ? 'date' : 'text'} required={['training_name','category','start_date'].includes(key)}
                            min={key==='end_date' ? form.data.start_date : undefined}
                            maxLength={key.endsWith('_date') ? undefined : ['category','certificate_number'].includes(key) ? 100 : 255}
                            value={form.data[key]} onChange={e => form.setData(key, e.target.value)} />
                        {form.errors[key] && <span className="text-destructive">{form.errors[key]}</span>}
                    </label>)}
                    <label className="grid gap-1.5 text-sm font-medium">Status<FormSelect className={nativeSelectClass()} value={form.data.status}
                        onValueChange={selectedValue => form.setData('status', selectedValue)}>{statuses.map(s => <option key={s}>{s}</option>)}</FormSelect></label>
                    <label className="grid gap-1.5 text-sm font-medium sm:col-span-2">Catatan
                        <Textarea maxLength={4000} value={form.data.notes} onChange={e => form.setData('notes', e.target.value)} /></label>
                    {[form.errors.notes,form.errors.status].map(error=>error && <p key={error} role="alert" className="text-destructive">{error}</p>)}
                    <div className="sm:col-span-2 xl:col-span-3"><Button disabled={form.processing || !form.data.user_id} type="submit"><Save className="size-4" /> Simpan Pelatihan</Button></div>
                </form>
            </CardContent></Card>}
            <Card><CardContent><h2 className="font-semibold">Daftar Pelatihan</h2>
                <p className="text-muted-foreground mb-4 text-sm">Riwayat pelatihan spesialis yang sudah tercatat.</p>
                <Input aria-label="Cari pelatihan" placeholder="Cari pelatihan atau tenaga medis..." value={search}
                    onChange={e => { setSearch(e.target.value); table.reset(); }} />
                <div className="my-3 min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                    {headings.map(([key, label]) => <SortHeading key={key} label={label} column={key} sort={table.sort} onSort={table.changeSort} />)}
                </TableRow></TableHeader><TableBody>{table.rows.map(t => <TableRow key={t.code} className="border-b">
                    <TableCell className="whitespace-nowrap p-3">{t.code}</TableCell><TableCell className="p-3">{t.user_name}<p className="text-muted-foreground">{t.position}</p></TableCell>
                    <TableCell className="p-3">{t.training_name}<p className="text-muted-foreground">{t.provider_name} · {t.category}{t.certificate_number && ` · ${t.certificate_number}`}</p></TableCell>
                    <TableCell className="whitespace-nowrap p-3">{t.start_date} – {t.end_date ?? '—'}</TableCell><TableCell className="p-3">{t.status}</TableCell><TableCell className="p-3">{t.notes ?? '—'}</TableCell>
                </TableRow>)}</TableBody></Table>{!filtered.length && <p className="text-muted-foreground p-4">Tidak ada pelatihan yang cocok.</p>}</div>
                <TablePagination page={table.page} pages={table.pages} size={table.size} total={table.total}
                    setPage={table.setPage} setSize={table.setSize} />
            </CardContent></Card>
        </main></AppShell></>;
}
