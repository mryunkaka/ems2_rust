import { Head, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

export default function SpreadsheetSettings(props:{spreadsheet_id:string;sheet_gid:string}) {
    const form = useForm({ spreadsheet_id: props.spreadsheet_id, sheet_gid: props.sheet_gid });
    const sync = useForm({});
    const {status} = usePage<{status?:string}>().props;
    const valid = /^[A-Za-z0-9_-]+$/.test(props.spreadsheet_id) && /^\d+$/.test(props.sheet_gid);
    return <><Head title="Spreadsheet Settings" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Spreadsheet Settings</h1><p className="text-muted-foreground text-sm">Konfigurasi sumber CSV Google Sheets.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent><form className="grid gap-4" onSubmit={e => {e.preventDefault();form.post('/dashboard/spreadsheet-settings');}}>
            <label className="grid gap-1 text-sm">Spreadsheet ID<Input required value={form.data.spreadsheet_id} onChange={e => form.setData('spreadsheet_id',e.target.value)} /></label>
            <label className="grid gap-1 text-sm">Sheet GID<Input required value={form.data.sheet_gid} onChange={e => form.setData('sheet_gid',e.target.value)} /></label>
            {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive">{e}</p>)}
            <Button type="submit" className="justify-self-start" disabled={form.processing || sync.processing}>Simpan Konfigurasi</Button>
        </form>{valid && <div className="mt-4 space-y-2 break-all text-sm">
            <p>CSV Aktif</p><code className="block">https://docs.google.com/spreadsheets/d/{props.spreadsheet_id}/export?format=csv&amp;gid={props.sheet_gid}</code>
            <Button type="button" variant="outline" disabled={sync.processing || form.processing || form.isDirty} onClick={() => sync.post('/dashboard/spreadsheet-settings/synchronize')}>
                {sync.processing ? 'Menyinkronkan…' : 'Sinkronkan Sekarang'}
            </Button>
            <a className="text-primary block underline" target="_blank" rel="noreferrer" href={'https://docs.google.com/spreadsheets/d/'+props.spreadsheet_id+'/edit?gid='+props.sheet_gid+'#gid='+props.sheet_gid}>Buka Spreadsheet</a>
        </div>}</CardContent></Card>
    </main></AppShell></>;
}
