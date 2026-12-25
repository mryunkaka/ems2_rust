import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Key = 'social_service' | 'assistant_minor' | 'assistant_major' | 'dpjp_minor' | 'dpjp_major';
type Values = Record<Key, number>;
type Setting = { kind: Key; points: number; updated_by: string | null; updated: string | null };
const labels: Record<Key,string> = { social_service: 'Kegiatan sosial', assistant_minor: 'Asisten tindakan minor',
    assistant_major: 'Asisten tindakan mayor', dpjp_minor: 'DPJP tindakan minor', dpjp_major: 'DPJP tindakan mayor' };
const keys = Object.keys(labels) as Key[];

type SettingChange = { id: number; kind: Key; old_points: number; new_points: number; changed_by: string; changed_at: string };
export default function ReductionSettings({ settings, history }: { settings: Setting[]; history: SettingChange[] }) {
    const initial = Object.fromEntries(keys.map(k => [k,settings.find(s => s.kind === k)?.points ?? 0])) as Values;
    const form = useForm<Values>(initial);
    const { status } = usePage<{ status?: string }>().props;
    return <><Head title="Medical Point Settings" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Medical Point Settings</h1>
            <p className="text-muted-foreground text-sm">Atur pengurangan poin otomatis berdasarkan peran pada rekam medis.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Nilai Pengurangan Aktif</h2>
            <form className="space-y-4" onSubmit={e => { e.preventDefault(); form.post('/dashboard/reduction-settings'); }}>
                {keys.map(k => { const setting = settings.find(s => s.kind === k); return <div key={k} className="border-border grid gap-3 rounded-xl border p-4 sm:grid-cols-[1fr_8rem]">
                    <div><p className="font-medium">{labels[k]}</p><p className="text-muted-foreground text-sm">
                        {setting?.updated_by ? `${setting.updated_by} · ${setting.updated}` : 'Nilai awal sistem'}</p></div>
                    <label className="grid gap-1 text-sm">Pengurangan<Input type="number" min={0} max={100} required value={form.data[k]} onChange={e => form.setData(k,Number(e.target.value))} /></label>
                </div>; })}
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <Button type="submit" disabled={form.processing}>Simpan Pengaturan</Button>
            </form></CardContent></Card>
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Riwayat Perubahan Nilai</h2>
            <div className="min-w-0"><Table className="w-full text-left text-sm">
                <TableHeader><TableRow>{['Waktu','Kegiatan / Peran','Perubahan','Diubah oleh'].map(h=><TableHead key={h} className="border-border border-b p-2">{h}</TableHead>)}</TableRow></TableHeader>
                <TableBody>{history.map(row=><TableRow key={row.id} className="border-border border-b">
                    <TableCell className="whitespace-nowrap p-2">{row.changed_at} WIB</TableCell><TableCell className="p-2">{labels[row.kind] ?? row.kind}</TableCell>
                    <TableCell className="p-2">−{row.old_points} → −{row.new_points} poin</TableCell><TableCell className="p-2">{row.changed_by}</TableCell>
                </TableRow>)}</TableBody>
            </Table></div>{!history.length && <p className="text-muted-foreground text-sm">Belum ada perubahan nilai.</p>}
        </CardContent></Card>
    </main></AppShell></>;
}
