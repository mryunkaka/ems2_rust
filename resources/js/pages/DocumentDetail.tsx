import { Table, TableBody, TableRow, TableCell } from '@/components/ui/table';
import { Head, Link, usePage } from '@inertiajs/react';
import { Building2, Calendar, FileText, Paperclip, UserRound } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

type Sheet = {name:string; rows:string[][]; truncated:boolean};
type Detail = {id:number; folder:number; title:string; division:string; filename:string; breadcrumb:string; uploader:string | null; created:string; extension:string | null; size_bytes:number; tags:string | null; text:string | null; status:string; available:boolean; can_edit:boolean; sheets:Sheet[] | null};
export default function DocumentDetail({detail}:{detail:Detail}) {
    const [showPdf, setShowPdf] = useState(false);
    const { url } = usePage();
    const extractedText = useRef<HTMLDivElement>(null);
    const extension = detail.filename.split('.').pop()?.toLowerCase();
    const fileUrl = '/dashboard/documents/'+detail.id+'/file';
    const query = new URL(url, 'http://localhost').searchParams.get('q')?.trim().slice(0, 200) ?? '';
    const text = detail.text ?? '';
    useEffect(() => {
        if (!query) return;
        const frame = window.requestAnimationFrame(() => {
            extractedText.current?.querySelector('mark')?.scrollIntoView({
                behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth',
                block: 'center',
            });
        });
        return () => window.cancelAnimationFrame(frame);
    }, [query, detail.id, text]);
    const terms = query
        ? text.toLocaleLowerCase().includes(query.toLocaleLowerCase())
            ? [query]
            : [...new Set(query.split(/\s+/))].sort((a, b) => b.length - a.length)
        : [];
    const escape = (s:string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const pattern = terms.length ? new RegExp('('+terms.map(escape).join('|')+')', 'gi') : null;
    const parts = pattern ? text.split(pattern) : [text];
    return <><Head title={detail.title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <Link href={'/dashboard/documents?folder='+detail.folder} className="text-primary text-sm underline">Kembali ke dokumen</Link>
        {detail.can_edit && <Link href={'/dashboard/document-management?edit='+detail.id} className="text-primary text-sm underline">Edit / Hapus</Link>}
        <header><h1 className="text-2xl font-semibold">{detail.title}</h1>
            <p className="text-muted-foreground break-words text-sm">{detail.breadcrumb}</p></header>
        <div className="text-muted-foreground flex flex-wrap gap-x-5 gap-y-2 text-sm">
            {[
                [UserRound, detail.uploader || '—'],
                [Building2, detail.division],
                [Calendar, detail.created],
                [FileText, `${(detail.extension || detail.filename.split('.').pop() || '').toUpperCase()} · ${Math.round(detail.size_bytes / 1024).toLocaleString('en-US')} KB`],
            ].map(([Icon, label], index) => {
                const MetadataIcon = Icon as typeof UserRound;
                return <span key={index} className="inline-flex items-center gap-1.5"><MetadataIcon className="size-4" /> {label as string}</span>;
            })}
        </div>
        {detail.tags?.trim() && <p className="text-muted-foreground flex items-center gap-2 text-sm"><Paperclip className="size-4" /> Tag: {detail.tags}</p>}
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Isi Dokumen</h2>
            {detail.available ? <a className="text-primary underline" href={fileUrl} target="_blank" rel="noreferrer">Buka berkas asli</a>
                : <p className="text-muted-foreground text-sm">Berkas asli belum tersedia di penyimpanan lokal.</p>}
            {detail.available && detail.sheets?.length ? detail.sheets.map((sheet, index) => <section key={index} className="space-y-2">
                <h3 className="font-medium">{sheet.name}</h3>
                <div className="min-w-0 rounded-lg border"><Table containerClassName="max-h-[70vh] overflow-auto" className="border-collapse text-sm"><TableBody>
                    {sheet.rows.map((row, r) => <TableRow key={r}>{row.map((cell, c) => <TableCell key={c} className="border px-3 py-1.5 whitespace-nowrap">{cell}</TableCell>)}</TableRow>)}
                </TableBody></Table></div>
                {sheet.truncated && <p className="text-muted-foreground text-sm">Pratinjau dibatasi hingga 300 baris dan 40 kolom.</p>}
            </section>) : <>
            {detail.available && extension === 'pdf' && detail.text && <Button type="button" variant="outline" onClick={() => setShowPdf(!showPdf)}>
                {showPdf ? 'Sembunyikan PDF' : 'Tampilkan PDF Asli'}</Button>}
            {detail.available && extension === 'pdf' && (!detail.text || showPdf) &&
                <iframe title="Pratinjau PDF" src={fileUrl} className="h-[75vh] w-full rounded-lg border" />}
            {detail.available && ['jpg','jpeg','png'].includes(extension ?? '') &&
                <img src={fileUrl} alt={detail.title} className="max-h-[75vh] max-w-full rounded-lg object-contain" />}
            {detail.text ? <div ref={extractedText} className="whitespace-pre-wrap break-words text-sm">{parts.map((part, index) => pattern && index % 2 === 1 ? <mark key={index} className="rounded bg-yellow-200 text-slate-900">{part}</mark> : part)}</div>
                : <p className="text-muted-foreground">Teks belum tersedia · {detail.status}</p>}
            </>}
        </CardContent></Card>
    </main></AppShell></>;
}
