import { Head } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';

type Person = { name: string; position: string; role: string; division: string; tenure: string };
const branches = [
    { name: 'Human Capital', children: ['Human Resource', 'Disciplinary Committee'] },
    { name: 'General Affair', children: [] },
    { name: 'Medical Affair', children: ['Forensic'] },
];

function People({ people }: { people: Person[] }) {
    if (!people.length) return <p className="text-muted-foreground text-sm">Manager aktif belum tersedia.</p>;
    return <div className="grid min-w-0 gap-2">{people.map(p =>
        <div key={p.name + '|' + p.role} className="border-border flex min-w-0 items-start gap-3 rounded-lg border p-3">
            <span className="bg-primary/10 text-primary flex size-9 shrink-0 items-center justify-center rounded-lg text-xs font-semibold" aria-hidden="true">
                {p.name.split(/\s+/).slice(0, 2).map(s => s[0]).join('').toUpperCase()}
            </span>
            <div className="min-w-0 space-y-1">
                <p className="break-words text-sm font-semibold">{p.name}</p>
                <p className="text-muted-foreground break-words text-xs">{p.position || '—'} · {p.role}</p>
                <p className="text-muted-foreground text-xs">Masa aktif {p.tenure}</p>
            </div>
        </div>
    )}</div>;
}

function Division({ title, people }: { title: string; people: Person[] }) {
    return <Card className="min-w-0">
        <CardContent className="space-y-3"><h2 className="text-base font-semibold">{title}</h2><People people={people} /></CardContent>
    </Card>;
}

export default function OrganizationStructure({ people }: { people: Person[] }) {
    const byDivision = (division: string) => people.filter(p => p.division === division);
    const directors = byDivision('Executive').filter(p => p.role === 'Director');
    const deputies = byDivision('Executive').filter(p => p.role === 'Vice Director');
    const divisions = ['Secretary', ...branches.flatMap(b => [b.name, ...b.children])];
    const activeDivisions = divisions.filter(d => byDivision(d).length > 0).length;
    return <><Head title="Organization Structure" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
            <div><h1 className="text-2xl font-semibold">Organization Structure</h1>
                <p className="text-muted-foreground text-sm">Bagan manager dari level executive sampai divisi operasional. Staff dan divisi medis tidak ditampilkan.</p></div>
            <a href="/dashboard/organization-structure/pdf?orientation=landscape&preview=1" target="_blank" rel="noreferrer"
                className="border-border rounded-full border px-4 py-2 text-sm">Preview PDF Landscape</a>
        </header>
        <div className="grid gap-3 sm:grid-cols-3">{[['Executive', directors.length + deputies.length], ['Divisi Aktif', activeDivisions], ['Total Manager', people.length]].map(([k, v]) =>
            <Card key={k}><CardContent><p className="text-muted-foreground text-sm">{k}</p><p className="text-2xl font-semibold">{v}</p></CardContent></Card>)}</div>
        <section className="mx-auto grid max-w-xl gap-2" aria-label="Executive leadership">
            <div className="flex justify-center"><Badge variant="secondary">Chief Executive Officer</Badge></div>
            <Division title="Director" people={directors} />
            <div className="bg-border mx-auto h-4 w-px" />
            <Division title="Deputy Director" people={deputies} />
            <div className="bg-border mx-auto h-4 w-px" />
            <Division title="Secretary" people={byDivision('Secretary')} />
        </section>
        <section className="grid items-start gap-4 lg:grid-cols-3" aria-label="Operational divisions">
            {branches.map(b => <div key={b.name} className="grid min-w-0 gap-2">
                <Division title={b.name} people={byDivision(b.name)} />
                {b.children.length > 0 && <div className="border-border ml-3 grid gap-2 border-l pl-3">
                    {b.children.map(c => <Division key={c} title={c} people={byDivision(c)} />)}
                </div>}
            </div>)}
        </section>
    </main></AppShell></>;
}
