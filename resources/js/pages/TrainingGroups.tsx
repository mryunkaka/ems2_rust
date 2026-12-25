import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Medic = { id: number; name: string; position: string | null; online: boolean; mentor: boolean };
type MentorResult = { id: number; full_name: string; role: string; position: string; division: string };
type Group = { id: number; code: string; name: string; philosophy: string | null; target_member_count: number; members: { name: string; role: string; position: string | null; gender: string | null; assignment_source: string | null }[] };
type SourceBatch = { captured_at: string; data: { registered: number; online: number; managers_online: number;
    members: { name: string; position: string; online: boolean }[] } };
type Props = { source: SourceBatch | null; unit: string; can_choose_unit: boolean; batch: number | null; medics: Medic[]; groups: Group[]; presence: boolean; can_manage: boolean; draft_scope: number };
export default function TrainingGroups({ batch, medics, groups, presence, can_manage, draft_scope, source, unit, can_choose_unit }: Props) {
    const [chosen, setChosen] = useState(batch?.toString() ?? '');
    const [chosenUnit, setChosenUnit] = useState(unit);
    const [search, setSearch] = useState('');
    const [mentorNames,setMentorNames]=useState<Record<number,string>>({});
    const [results, setResults] = useState<MentorResult[]>([]);
    const [searchState, setSearchState] = useState<'idle' | 'loading' | 'ready' | 'error'>('idle');
    const form = useForm({ batch: batch ?? 1, group_size: 3, mentor_ids: [] as number[], unit });
    const draftKey = batch ? `training-mentor-draft:${draft_scope}:${unit}:${batch}` : null;
    const loadedDraft = useRef<string | null>(null);
    useEffect(() => {
        if (loadedDraft.current === draftKey) return;
        loadedDraft.current = draftKey;
        let ids: number[] = [];
        try {
            const saved: unknown = JSON.parse(draftKey ? localStorage.getItem(draftKey) ?? '[]' : '[]');
            if (Array.isArray(saved)) ids = saved.filter((id): id is number => typeof id === 'number' && medics.some(m => m.id === id && m.mentor && m.online));
        } catch { /* Storage may be disabled. */ }
        form.setData('mentor_ids', ids);
    }, [draftKey, medics, form]);
    const { status } = usePage<{ status?: string }>().props;
    const base = '/dashboard/training-groups';
    const mentors = medics.filter(m => m.mentor && m.online);
    const trainees = medics.filter(m => !m.mentor);
    useEffect(() => {
        const query = search.trim();
        if (query.length < 2) {
            setResults([]);
            setSearchState('idle');
            return;
        }
        const controller = new AbortController();
        setResults([]);
        setSearchState('loading');
        const timer = window.setTimeout(async () => {
            try {
                const params = new URLSearchParams({ q: query, unit_code: unit });
                const response = await fetch('/ajax/search_available_managers.php?' + params, {
                    signal: controller.signal, headers: { Accept: 'application/json' },
                });
                if (!response.ok) throw new Error('Search unavailable');
                const data: unknown = await response.json();
                if (!Array.isArray(data)) throw new Error('Invalid search response');
                if (!controller.signal.aborted) {
                    const available=data as MentorResult[];
                    setMentorNames(previous=>({...previous,...Object.fromEntries(available.map(m=>[m.id,m.full_name]))}));
                    setResults(available);
                    setSearchState('ready');
                }
            } catch {
                if (!controller.signal.aborted) setSearchState('error');
            }
        }, 180);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [search, unit]);
    function toggleMentor(id: number) {
        const ids = form.data.mentor_ids.includes(id) ? form.data.mentor_ids.filter(v => v !== id) : [...form.data.mentor_ids,id];
        form.setData('mentor_ids', ids);
        try { if (draftKey) localStorage.setItem(draftKey, JSON.stringify(ids)); } catch { /* Storage may be disabled. */ }
    }
    function resetMentors() {
        form.setData('mentor_ids', []);
        try { if (draftKey) localStorage.removeItem(draftKey); } catch { /* Storage may be disabled. */ }
    }
    return <><Head title="Training Groups" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Training Groups</h1><p className="text-muted-foreground text-sm">Kelompok pelatihan medis dan mentor per batch.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="flex flex-wrap items-center gap-3">
            <Badge variant={presence ? 'default' : 'secondary'}>{presence ? 'Online' : 'Offline'}</Badge>
            <Button variant="outline" onClick={() => router.post(base+'/presence',{ status:presence ? 'offline' : 'online', unit })}>
                {presence ? 'Jadikan Offline' : 'Jadikan Online'}</Button>
            <Link href="/dashboard/user-availability" className={buttonVariants({variant:'outline'})}>User Availability</Link>
        </CardContent></Card>
        <Card><CardContent className="space-y-4"><form className="flex flex-wrap items-end gap-3" onSubmit={e => {
            e.preventDefault(); router.get(base,{ batch:chosen, unit:chosenUnit });
        }}>{can_choose_unit && <label className="grid gap-1 text-sm">Unit
            <FormSelect className={nativeSelectClass()} value={chosenUnit} onValueChange={selectedValue => setChosenUnit(selectedValue)}>
                <option value="roxwood">Roxwood</option><option value="alta">Alta</option>
            </FormSelect></label>}<label className="grid gap-1 text-sm">Batch<Input type="number" min={1} max={26} required value={chosen} onChange={e => setChosen(e.target.value)} /></label>
            <Button type="submit">Buka Batch</Button></form>
            {batch && <><h2 className="font-semibold">Batch {batch}</h2><div className="grid gap-3 sm:grid-cols-2">
                {[true,false].map(online => <div key={String(online)} className="border-border rounded-xl border p-3">
                    <h3 className="font-medium">{online ? 'Online' : 'Belum Online'} ({trainees.filter(m => m.online === online).length})</h3>
                    {trainees.filter(m => m.online === online).map(m => <p className="text-muted-foreground text-sm" key={m.id}>{m.name} · {m.position}</p>)}
                </div>)}</div></>}
        </CardContent></Card>
        {batch && source && <Card><CardContent className="space-y-3">
            <h2 className="font-semibold">Snapshot EMS2</h2>
            <p className="text-muted-foreground text-sm">Diambil {source.captured_at}. Daftar lokal tetap digunakan untuk membuat kelompok.</p>
            <div className="grid gap-2 sm:grid-cols-3">
                <div className="rounded-xl border p-3"><p className="text-muted-foreground text-sm">Terdaftar sumber</p><p className="font-semibold">{source.data.registered}</p></div>
                <div className="rounded-xl border p-3"><p className="text-muted-foreground text-sm">Online sumber</p><p className="font-semibold">{source.data.online}</p></div>
                <div className="rounded-xl border p-3"><p className="text-muted-foreground text-sm">Manager online sumber</p><p className="font-semibold">{source.data.managers_online}</p></div>
            </div>
            <details className="rounded-xl border p-3">
                <summary className="cursor-pointer font-medium">Daftar medis sumber</summary>
                <div className="mt-3 grid gap-3 sm:grid-cols-2">
                    {[true, false].map(online => <div key={String(online)}>
                        <h3 className="font-medium">{online ? 'Online' : 'Belum Online'}</h3>
                        {source.data.members.filter(m => m.online === online).map((m, i) =>
                            <p key={i} className="text-muted-foreground text-sm">{m.name} · {m.position}</p>)}
                    </div>)}
                </div>
            </details>
        </CardContent></Card>}
        {batch && can_manage && <Card><CardContent><form className="space-y-3" onSubmit={e => {
            e.preventDefault(); form.transform(d => ({ ...d, batch, unit })); form.post(base, { onSuccess: resetMentors });
        }}><h2 className="font-semibold">Generate Kelompok Batch {batch}</h2>
            <label className="grid gap-1 text-sm">Jumlah medis per kelompok<Input type="number" min={1} max={20} required value={form.data.group_size}
                onChange={e => form.setData('group_size',Number(e.target.value))} /></label>
            <p className="text-muted-foreground text-sm" aria-live="polite">{trainees.filter(m=>m.online).length} medis online · {form.data.group_size>0 && form.data.group_size<=20 ? Math.ceil(trainees.filter(m=>m.online).length/form.data.group_size) : '—'} kelompok · {mentors.length} mentor online</p>
            <Input aria-label="Cari mentor online" placeholder="Cari mentor online"  value={search} onChange={e => setSearch(e.target.value)} />
            <p className="text-muted-foreground text-sm">Prioritas mengikuti urutan pilihan. Mentor yang sudah offline akan dilewati. Mentor online lainnya tetap ikut dibagikan. Generate mengganti kelompok aktif batch ini.</p>
            {!!form.data.mentor_ids.length && <Button type="button" variant="outline" onClick={resetMentors}>Hapus Pilihan Mentor</Button>}
            {!!form.data.mentor_ids.length && <div className="flex flex-wrap gap-2">
                {form.data.mentor_ids.map((id,index) =>
                    <Button key={id} type="button" variant="outline" size="sm" onClick={() => toggleMentor(id)}>
                        {index+1}. {mentorNames[id] ?? mentors.find(m=>m.id===id)?.name ?? 'Mentor '+id} ×
                    </Button>)}
            </div>}
            {searchState === 'loading' && <p role="status" className="text-muted-foreground text-sm">Mencari mentor online...</p>}
            {searchState === 'error' && <p role="alert" className="text-destructive text-sm">Pencarian mentor gagal. Coba lagi.</p>}
            {searchState === 'ready' && !results.length && <p className="text-muted-foreground text-sm">Mentor online tidak ditemukan.</p>}
            {searchState === 'ready' && results.map(m => <label key={m.id} className="flex items-center gap-2 rounded-xl border p-3 text-sm">
                <Checkbox  checked={form.data.mentor_ids.includes(m.id)} onCheckedChange={() => toggleMentor(m.id)} />
                <span><span className="block font-medium">{m.full_name}</span>
                    <span className="text-muted-foreground">{m.role} · {m.position} · {m.division}</span></span>
            </label>)}
            {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
            <Button type="submit" disabled={form.processing}>Generate Kelompok</Button>
        </form></CardContent></Card>}
        {!!groups.length && <Card><CardContent className="space-y-3"><h2 className="font-semibold">Kelompok Aktif</h2>
            {groups.map(g => <div key={g.id} className="border-border space-y-3 rounded-xl border p-4">
                <div className="flex flex-wrap items-start justify-between gap-2"><div>
                    <h3 className="font-semibold">{g.name}</h3>
                    <p className="text-muted-foreground text-sm">{g.code} · Target {g.target_member_count} medis</p>
                </div><Badge variant="secondary">{g.members.filter(m => m.role === 'trainee').length} medis · {g.members.filter(m => m.role === 'mentor').length} mentor</Badge></div>
                <p className="text-muted-foreground text-sm">{g.philosophy ?? '-'}</p>
                <div className="grid gap-3 md:grid-cols-2">{(['mentor','trainee'] as const).map(role => <div key={role} className="space-y-2">
                    <h4 className="text-sm font-medium">{role === 'mentor' ? 'Mentor' : 'Anggota'}</h4>
                    {!g.members.some(m => m.role === role) && <p className="text-muted-foreground text-sm">Belum ada {role === 'mentor' ? 'mentor' : 'anggota'} aktif.</p>}
                    {g.members.filter(m => m.role === role).map((m,i) => <div key={i} className="border-border rounded-xl border p-3">
                        <div className="flex flex-wrap items-center justify-between gap-2"><span className="text-sm font-medium">{m.name}</span>
                            <Badge variant={m.assignment_source === 'auto_online_fill' ? 'default' : 'secondary'}>
                                {m.assignment_source === 'auto_online_fill' ? 'Baru Masuk Online' : m.assignment_source === 'manual_manager' ? 'Manager Pilihan' : 'Generate Awal'}
                            </Badge></div>
                        <p className="text-muted-foreground text-sm">{m.position ?? '-'}</p>
                    </div>)}
                </div>)}</div>
            </div>)}
            <a className={buttonVariants({variant:"outline"})} href={base+'/export?batch='+batch+'&unit='+unit+'&format=text'} download>Export Teks</a>
            <a className={buttonVariants({variant:"outline"})} href={base+'/export?batch='+batch+'&unit='+unit} download>Export Excel</a>
            {can_manage && <Button variant="destructive" onClick={() => { if (confirm('Tutup semua kelompok aktif batch ini?')) router.post(base+'/close',{ batch, unit }); }}>Tutup Kelompok</Button>}
        </CardContent></Card>}
    </main></AppShell></>;
}
