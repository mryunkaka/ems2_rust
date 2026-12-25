import { Head, useForm, usePage } from '@inertiajs/react';
import { useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Medic = { id: number; name: string; position: string | null; batch: number | null; citizen_id: string | null; role: string | null; division: string | null; documents: {key:string; label:string}[] };
const kinds = [
    ['file_ktp', 'KTP'], ['file_skb', 'SKB'], ['file_sim', 'SIM'], ['file_kta', 'KTA'],
    ['sertifikat_heli', 'Sertifikat Heli'], ['sertifikat_operasi', 'Sertifikat Operasi'],
] as const;
type Kind = typeof kinds[number][0];
type Other = { id: number; name: string; file: File | null };
const emptyFiles: Record<Kind, File | null> = {
    file_ktp: null, file_skb: null, file_sim: null, file_kta: null, sertifikat_heli: null, sertifikat_operasi: null,
};
async function prepareImage(file:File) {
    if (!['image/jpeg','image/png'].includes(file.type)) throw new Error(file.name+' harus berupa JPG atau PNG.');
    const image=await createImageBitmap(file);
    const canvas=document.createElement('canvas');
    try {
        canvas.width=Math.min(1200,image.width);
        canvas.height=Math.max(1,Math.round(image.height*canvas.width/image.width));
        const context=canvas.getContext('2d');
        if (!context) throw new Error('Gambar tidak dapat diproses.');
        context.drawImage(image,0,0,canvas.width,canvas.height);
        let blob:Blob|null=null;
        for (let quality=90;quality>=70;quality-=5) {
            blob=await new Promise<Blob|null>(resolve=>canvas.toBlob(resolve,file.type,quality/100));
            if (!blob) throw new Error('Gagal memproses '+file.name);
            if (file.type==='image/png' || blob.size<=300000) break;
        }
        if (!blob || blob.size>4*1024*1024) throw new Error(file.name+' masih melebihi 4 MB setelah diproses.');
        return new File([blob],file.name,{type:file.type});
    } finally {
        image.close();
        canvas.width=canvas.height=0;
    }
}

export default function MedicalDocuments({ medics, suggestions }: { medics: Medic[]; suggestions: string[] }) {
    const page = usePage<{ status?: string }>();
    const initialId = new URL(page.url, 'http://localhost').searchParams.get('medic_id');
    const initialMedic = medics.find(m => String(m.id) === initialId) ?? null;
    const [search, setSearch] = useState(initialMedic?.name ?? '');
    const [selectedId, setSelectedId] = useState<number | null>(initialMedic?.id ?? null);
    const selected = medics.find(m => m.id === selectedId) ?? null;
    const [files, setFiles] = useState<Record<Kind, File | null>>(emptyFiles);
    const [others, setOthers] = useState<Other[]>([]);
    const nextOtherId = useRef(0);
    const [fileKey, setFileKey] = useState(0);
    const form = useForm({});
    const { status } = page.props;
    const matches = medics.filter(m => [m.name,m.position,m.batch,m.citizen_id,m.division,m.role].join(' ').toLowerCase().includes(search.toLowerCase())).slice(0,30);
    const [preparing,setPreparing]=useState(false);
    const [imageError,setImageError]=useState('');
    const busy=preparing || form.processing;
    const count=Object.values(files).filter(Boolean).length+others.filter(o=>o.file).length;
    const names=others.map(o=>o.name.trim().replace(/\s+/g,' ').toLowerCase());
    const duplicate=names.some((name,i)=>name && names.indexOf(name)!==i);
    async function submit(e: React.FormEvent) {
        e.preventDefault();
        if (!selected || busy || !count || duplicate) return;
        setPreparing(true);
        setImageError('');
        form.clearErrors();
        try {
            const data = new FormData();
            data.append('medic', String(selected.id));
            for (const [key] of kinds) {
                const file=files[key];
                if (file) data.append(key,await prepareImage(file));
            }
            for (const other of others) {
                const name=other.name.trim().replace(/\s+/g,' ');
                if (!other.file || !name || new TextEncoder().encode(name).length>100)
                    throw new Error('Lengkapi nama dokumen lainnya, maksimal 100 byte per nama.');
                data.append('other_doc_names[]',name);
                data.append('other_doc_files[]',await prepareImage(other.file));
            }
            form.transform(() => data);
            form.post('/dashboard/medical-documents', { forceFormData: true, onSuccess: () => {
                setFiles(emptyFiles); setOthers([]); setFileKey(k => k+1);
            } });
        } catch(error) {
            setImageError(error instanceof Error && !(error instanceof DOMException) ? error.message : 'Gambar tidak dapat dibaca. Pilih kembali berkas JPG atau PNG.');
        } finally {
            setPreparing(false);
        }
    }
    return <><Head title="Medical Document Upload" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Medical Document Upload</h1>
            <p className="text-muted-foreground text-sm">Unggah dokumen untuk medis aktif tanpa masuk ke akun medis tersebut.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Pilih Medis Aktif</h2>
            <Input disabled={busy} placeholder="Cari nama, jabatan, batch, atau Citizen ID" value={search} onChange={e => { setImageError(''); form.clearErrors(); setSearch(e.target.value); setSelectedId(null); setFiles(emptyFiles); setOthers([]); setFileKey(k => k+1); }} />
            {!selected && <div className="max-h-60 space-y-1 overflow-y-auto">{matches.map(m => <Button key={m.id} variant="outline" className="w-full justify-start"
                onClick={() => { setSelectedId(m.id); setSearch(m.name); }}>{m.name} · {m.position ?? '—'} · Batch {m.batch ?? '—'}</Button>)}
                {!matches.length && <p className="text-muted-foreground text-sm">Medis tidak ditemukan.</p>}</div>}
            {selected && <div className="space-y-2"><p className="font-medium">{selected.name} · {selected.position ?? '—'}</p>
                <dl className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
                    {Object.entries({'Role':selected.role,Divisi:selected.division,Batch:selected.batch,'Citizen ID':selected.citizen_id}).map(([label,value])=>
                        <div key={label}><dt className="text-muted-foreground">{label}</dt><dd className="break-words">{value || '—'}</dd></div>)}
                </dl>
                <p className="text-muted-foreground text-sm">Pilih dokumen untuk melihatnya di tab baru.</p>
                <div className="flex flex-wrap gap-1">{selected.documents.length ? selected.documents.map(d => <a key={d.key} target="_blank" rel="noreferrer"
                    href={'/dashboard/medical-documents/'+selected.id+'/'+encodeURIComponent(d.key)}>
                    <Badge variant="secondary" className="underline">{d.label}</Badge></a>) : '—'}</div></div>}
        </CardContent></Card>
        {selected && <Card><CardContent><form className="space-y-4" onSubmit={submit}><fieldset disabled={busy} className="min-w-0 space-y-4">
            <div><h2 className="font-semibold">Upload Dokumen</h2><p className="text-muted-foreground text-sm">JPG atau PNG. Gambar diperkecil hingga lebar 1.200 piksel, maksimal 4 MB setelah diproses. Unggahan baru menggantikan dokumen sejenis.</p></div>
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3" key={fileKey}>{kinds.map(([key,label]) =>
                <label className="grid min-w-0 gap-1 text-sm" key={key}>{label}<Input type="file" accept="image/png,image/jpeg"
                    onChange={e => setFiles(f => ({ ...f, [key]: e.target.files?.[0] ?? null }))} />
                    {files[key] && <span className="break-all text-muted-foreground">{files[key]?.name} · {Math.ceil((files[key]?.size ?? 0)/1024)} KB</span>}</label>)}</div>
            <h3 className="font-medium">File Lainnya</h3>
            <datalist id="medical-document-names">{suggestions.map(name => <option key={name} value={name} />)}</datalist>
            {others.map(o => <div key={o.id} className="grid gap-2 sm:grid-cols-[1fr_1fr_auto]">
                <Input required maxLength={100} list="medical-document-names" placeholder="Nama dokumen" value={o.name} onChange={e => setOthers(a => a.map(v => v.id === o.id ? { ...v, name:e.target.value } : v))} />
                <Input required type="file" accept="image/png,image/jpeg" onChange={e => setOthers(a => a.map(v => v.id === o.id ? { ...v, file:e.target.files?.[0] ?? null } : v))} />
                <Button type="button" variant="outline" onClick={() => setOthers(a => a.filter(v => v.id !== o.id))}>Hapus</Button>
            </div>)}
            <Button type="button" variant="outline" disabled={others.length >= 10} onClick={() => { const id = nextOtherId.current++; setOthers(a => [...a,{id,name:'',file:null}]); }}>Tambah File Lainnya</Button>
            </fieldset>
            {imageError && <p role="alert" className="text-destructive text-sm">{imageError}</p>}
            {duplicate && <p role="alert" className="text-destructive text-sm">Nama dokumen lainnya tidak boleh berulang dalam satu unggahan.</p>}
            {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{String(e)}</p>)}
            <div><Button type="submit" disabled={busy || !count || duplicate}>{preparing?'Memproses gambar…':form.processing?'Mengunggah…':'Unggah dokumen ('+count+')'}</Button></div>
        </form></CardContent></Card>}
    </main></AppShell></>;
}
