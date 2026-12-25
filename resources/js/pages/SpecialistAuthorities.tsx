import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';
import { Autocomplete, AutocompleteContent, AutocompleteEmpty, AutocompleteInput, AutocompleteItem, AutocompleteList } from '@/components/reui/autocomplete';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Choice = { id: number; label: string; medic_id?: number | null };
type Assessment = { id: number; code: string; name: string; request: number; from_position: string; to_position: string; clinical: number; training: number;
    readiness: number; total: number; recommendation: string; notes: string | null; assessor: string };
type Authorization = { id: number; code: string; name: string; specialty: string; scope: string; effective: string;
    expiry: string | null; status: string; assessment: number | null; assessment_code: string | null; approver: string | null; notes: string | null };
type Props = { mode: 'assessments' | 'authorizations'; choices?: Choice[]; medics?: Choice[];
    assessments: Assessment[] | Choice[]; authorizations?: Authorization[] };
const selectClass = 'border-border bg-background w-full rounded-lg border px-3 py-2';
const recommendations: Record<string, string> = { recommended: 'Direkomendasikan', follow_up_required: 'Perlu tindak lanjut', not_recommended: 'Tidak direkomendasikan' };

type Column<T> = { label: string; value: (row: T) => string; render?: (row: T) => ReactNode };

function HistoryTable<T extends { id: number }>({ rows, columns }: { rows: T[]; columns: Column<T>[] }) {
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(0);
    const [sort, setSort] = useState<{ column: number; descending: boolean } | null>(null);
    const filtered = rows.filter(row => columns.some(column => column.value(row).toLowerCase().includes(search.trim().toLowerCase())));
    if (sort) {
        const value = columns[sort.column].value;
        filtered.sort((a, b) => value(a).localeCompare(value(b), 'id', { numeric: true }) * (sort.descending ? -1 : 1));
    }
    const pages = Math.max(1, Math.ceil(filtered.length / 10));
    const current = Math.min(page, pages - 1);
    return <div className="space-y-3">
        <Input placeholder="Cari riwayat" aria-label="Cari riwayat" value={search} onChange={e => { setSearch(e.target.value); setPage(0); }} />
        <div className="border-border min-w-0 rounded-xl border">
            <Table className="w-full text-left text-sm">
                <TableHeader className="bg-muted/60"><TableRow>{columns.map((column, index) => <TableHead key={column.label} scope="col"
                    aria-sort={sort?.column === index ? (sort.descending ? 'descending' : 'ascending') : 'none'} className="whitespace-nowrap px-3 py-2">
                    <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 inline-flex items-center gap-1 font-medium" onClick={() => {
                        setSort({ column: index, descending: sort?.column === index ? !sort.descending : false }); setPage(0);
                    }}>{column.label}<span aria-hidden="true" className="text-muted-foreground">{sort?.column === index ? sort.descending ? <SortArrowDown aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUp aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span></Button>
                </TableHead>)}</TableRow></TableHeader>
                <TableBody>{filtered.slice(current * 10, current * 10 + 10).map(row => <TableRow key={row.id} className="border-border border-t">
                    {columns.map(column => <TableCell key={column.label} className="whitespace-nowrap px-3 py-3 align-top">{column.render ? column.render(row) : column.value(row)}</TableCell>)}
                </TableRow>)}
                {!filtered.length && <TableRow><TableCell colSpan={columns.length} className="text-muted-foreground px-3 py-6">Belum ada data.</TableCell></TableRow>}
                </TableBody>
            </Table>
        </div>
        <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-2 text-sm">
            <span>{filtered.length} data · Halaman {current + 1} dari {pages}</span>
            <div className="flex gap-2">
                <Button type="button" variant="outline" size="sm" disabled={current === 0} onClick={() => setPage(current - 1)}>Sebelumnya</Button>
                <Button type="button" variant="outline" size="sm" disabled={current + 1 >= pages} onClick={() => setPage(current + 1)}>Berikutnya</Button>
            </div>
        </div>
    </div>;
}

const assessmentColumns: Column<Assessment>[] = [
    { label: 'Kode', value: a => a.code },
    { label: 'Tenaga Medis', value: a => a.name },
    { label: 'Pengajuan', value: a => String(a.request), render: a => <><strong>REQ-{String(a.request).padStart(5, '0')}</strong><p className="text-muted-foreground">{a.from_position} → {a.to_position}</p></> },
    { label: 'Skor', value: a => String(a.total), render: a => <>{a.total.toFixed(2)}<p className="text-muted-foreground">Klinis {a.clinical} · Pelatihan {a.training} · Kesiapan {a.readiness}</p></> },
    { label: 'Rekomendasi', value: a => recommendations[a.recommendation] ?? a.recommendation },
    { label: 'Assessor', value: a => a.assessor },
    { label: 'Catatan', value: a => a.notes ?? '—' },
];

const authorizationColumns: Column<Authorization>[] = [
    { label: 'Kode', value: a => a.code },
    { label: 'Tenaga Medis', value: a => a.name, render: a => <><strong>{a.name}</strong><p className="text-muted-foreground">{a.approver ?? '—'}</p></> },
    { label: 'Spesialisasi', value: a => a.specialty },
    { label: 'Periode', value: a => a.effective, render: a => <>{a.effective}<p className="text-muted-foreground">{a.expiry ?? '—'}</p></> },
    { label: 'Status', value: a => a.status },
    { label: 'Catatan', value: a => a.notes ?? '—' },
    { label: 'Lingkup', value: a => a.scope },
    { label: 'Penilaian', value: a => a.assessment_code ?? '—' },
];

function MedicPicker({ choices, selected, onSelect }: {
    choices: Choice[]; selected: number; onSelect: (id: number) => void;
}) {
    const [query, setQuery] = useState('');
    const [open, setOpen] = useState(false);
    const selectedChoice = choices.find(choice => choice.id === selected);
    const value = selectedChoice ? `${selectedChoice.label} (#${selectedChoice.id})` : query;
    const matches = choices.filter(choice => `${choice.label} (#${choice.id})`.toLocaleLowerCase('id')
        .includes(value.toLocaleLowerCase('id'))).slice(0, 30);
    function select(choice: Choice) {
        setQuery('');
        onSelect(choice.id);
        setOpen(false);
    }
    return <div className="grid gap-1 text-sm"><label htmlFor="authorization-medic">Tenaga Medis</label>
        <Autocomplete items={matches} value={value} open={open} onOpenChange={setOpen} filter={null}
            itemToStringValue={choice => `${choice.label} (#${choice.id})`}
            onValueChange={(text, details) => {
                if (details.reason === 'input-change') {
                    setQuery(text);
                    onSelect(0);
                    setOpen(true);
                }
                if (details.reason === 'item-press') {
                    const choice = matches.find(item => `${item.label} (#${item.id})` === text);
                    if (choice) select(choice);
                }
            }}>
            <AutocompleteInput id="authorization-medic" placeholder="Ketik nama tenaga medis" autoComplete="off"
                onFocus={() => setOpen(true)} onClick={() => setOpen(true)} />
            <AutocompleteContent><AutocompleteEmpty>Tidak ada nama yang cocok.</AutocompleteEmpty>
                <AutocompleteList>{matches.map(choice => <AutocompleteItem key={choice.id} value={choice} onClick={() => select(choice)}>
                    {choice.label} · #{choice.id}
                </AutocompleteItem>)}</AutocompleteList>
            </AutocompleteContent>
        </Autocomplete>
    </div>;
}

export default function SpecialistAuthorities(props: Props) {
    const { status } = usePage<{ status?: string }>().props;
    const [requestQuery,setRequestQuery]=useState('');
    const assessment = useForm({ request_id: 0, clinical: 0, training: 0, readiness: 0, recommendation: 'recommended', notes: '' });
    const authorization = useForm({ user_id: 0, assessment_id: null as number | null, specialty: '', scope: '', effective: '', expiry: null as string | null, status: 'active', notes: '' });
    const isAssessment = props.mode === 'assessments';
    const title = isAssessment ? 'Specialist Assessments' : 'Specialist Authorizations';
    return <><Head title={title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">{title}</h1><p className="text-muted-foreground text-sm">
            {isAssessment ? 'Penilaian kesiapan klinis, pelatihan, dan promosi jabatan medis.' : 'Kelola kewenangan praktik dan masa berlaku spesialis.'}</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">{isAssessment ? 'Form Penilaian' : 'Form Otorisasi'}</h2>
            {isAssessment ? <form className="space-y-4" onSubmit={e => { e.preventDefault(); assessment.post('/dashboard/specialist-assessments', { onSuccess: () => { assessment.reset(); setRequestQuery(''); } }); }}>
                <Input type="search" aria-label="Cari pengajuan jabatan" placeholder="Cari pengajuan jabatan" value={requestQuery} onChange={e=>setRequestQuery(e.target.value)} />
                <label className="grid gap-1 text-sm">Pengajuan Jabatan<FormSelect className={nativeSelectClass(selectClass)} required value={assessment.data.request_id || ''} onValueChange={selectedValue => assessment.setData('request_id', Number(selectedValue))}>
                    <option value="">Pilih pengajuan</option>{props.choices?.filter(c=>c.id===assessment.data.request_id || c.label.toLowerCase().includes(requestQuery.trim().toLowerCase())).map(c => <option key={c.id} value={c.id}>{c.label}</option>)}</FormSelect></label>
                <div className="grid gap-3 sm:grid-cols-3">{(['clinical','training','readiness'] as const).map((key,i) => <label key={key} className="grid gap-1 text-sm">{['Nilai Klinis','Nilai Pelatihan','Nilai Kesiapan'][i]}
                    <Input type="number" min={0} max={100} required value={assessment.data[key]} onChange={e => assessment.setData(key, Number(e.target.value))} /></label>)}</div>
                <output className="block text-sm">Total nilai {assessment.data.clinical + assessment.data.training + assessment.data.readiness} / 300</output>
                <label className="grid gap-1 text-sm">Rekomendasi<FormSelect className={nativeSelectClass(selectClass)} value={assessment.data.recommendation} onValueChange={selectedValue => assessment.setData('recommendation',selectedValue)}>
                    {Object.entries(recommendations).map(([key,label]) => <option key={key} value={key}>{label}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={5000} value={assessment.data.notes} onChange={e => assessment.setData('notes',e.target.value)} /></label>
                {Object.values(assessment.errors).map((error,i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <Button type="submit" disabled={assessment.processing || !assessment.data.request_id}>Simpan Penilaian</Button>
            </form> : <form className="space-y-4" onSubmit={e => { e.preventDefault(); authorization.post('/dashboard/specialist-authorizations', { onSuccess: () => authorization.reset() }); }}>
                <div className="grid gap-3 md:grid-cols-2">
                    <MedicPicker choices={props.medics ?? []} selected={authorization.data.user_id}
                        onSelect={id => authorization.setData(data => ({ ...data, user_id: id, assessment_id: null }))} />
                    <label className="grid gap-1 text-sm">Hasil Penilaian<FormSelect className={nativeSelectClass(selectClass)} value={authorization.data.assessment_id ?? ''} onValueChange={selectedValue => authorization.setData('assessment_id',selectedValue ? Number(selectedValue) : null)}>
                        <option value="">Tanpa penilaian</option>{(props.assessments as Choice[]).filter(c => c.medic_id === authorization.data.user_id).map(c => <option key={c.id} value={c.id}>{c.label}</option>)}</FormSelect></label>
                    <label className="grid gap-1 text-sm">Spesialisasi<Input required maxLength={150} value={authorization.data.specialty} onChange={e => authorization.setData('specialty',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Tanggal Efektif<Input type="date" required value={authorization.data.effective} onChange={e => authorization.setData('effective',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Tanggal Berakhir<Input type="date" min={authorization.data.effective} value={authorization.data.expiry ?? ''} onChange={e => authorization.setData('expiry',e.target.value || null)} /></label>
                    <label className="grid gap-1 text-sm">Status<FormSelect className={nativeSelectClass(selectClass)} value={authorization.data.status} onValueChange={selectedValue => authorization.setData('status',selectedValue)}>
                        {['active','expired','revoked'].map(s => <option key={s}>{s}</option>)}</FormSelect></label>
                </div>
                <label className="grid gap-1 text-sm">Privilege Scope<Textarea maxLength={5000} required value={authorization.data.scope} onChange={e => authorization.setData('scope',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={5000} value={authorization.data.notes} onChange={e => authorization.setData('notes',e.target.value)} /></label>
                {Object.values(authorization.errors).map((error,i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <Button type="submit" disabled={authorization.processing || !authorization.data.user_id}>Simpan Otorisasi</Button>
            </form>}
        </CardContent></Card>
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">{isAssessment ? 'Riwayat Penilaian' : 'Daftar Otorisasi'}</h2>
            {isAssessment ? <HistoryTable rows={props.assessments as Assessment[]} columns={assessmentColumns} />
                : <HistoryTable rows={props.authorizations ?? []} columns={authorizationColumns} />}
        </CardContent></Card>
    </main></AppShell></>;
}
