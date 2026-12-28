import { Head, Link, router } from '@inertiajs/react';
import { ExternalLink, RefreshCw, UserRoundSearch } from 'lucide-react';
import { csrfHeaders } from '@/lib/csrf';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { PageHeading } from '@/components/reui/page-heading';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';

type Buyer = { citizen_id: string; purchases: number; latest: string; empty_name: boolean; seller: string; items: string; result: string | null; checked: string | null; reviewer: string | null };
type Props = { buyers: Buyer[]; unit: string; can_sync: boolean };
const size = 25;
const number = new Intl.NumberFormat('id-ID');

export default function MissingConsumerProfiles({ buyers, unit, can_sync }: Props) {
    const [tab, setTab] = useState(0);
    const [error, setError] = useState('');
    const busy = useRef(false);
    function refresh() {
        if (busy.current || document.hidden) return;
        busy.current = true;
        setLoading(true);
        router.reload({ only: ['buyers'], onFinish: () => { busy.current = false; setLoading(false); } });
    }
    useEffect(() => {
        const timer = setInterval(refresh, 10000);
        window.addEventListener('focus', refresh);
        return () => { clearInterval(timer); window.removeEventListener('focus', refresh); };
    }, []);
    async function check(id: string, result: 'verified' | 'retry') {
        if (busy.current || (result === 'verified' && !confirm('Saya sudah mencari Citizen ID '+id+' langsung di MDT dan memastikan tidak ada hasil. Simpan verifikasi?'))) return;
        busy.current = true;
        setLoading(true);
        setError('');
        try {
            const response = await fetch('/dashboard/consumers/missing-profiles/check', {
                method:'POST', headers:{...csrfHeaders(), 'X-EMS-Hospital':unit, Accept:'application/json','Content-Type':'application/json'},
                body:JSON.stringify({unit, citizen_id:id, result})
            });
            if (!response.ok || !(await response.json()).saved) throw new Error();
        } catch { setError('Verifikasi gagal disimpan. Periksa sesi dan status profil terbaru.'); }
        finally { busy.current = false; setLoading(false); refresh(); }
    }
    const [query, setQuery] = useState('');
    const [page, setPage] = useState(1);
    const [loading, setLoading] = useState(false);
    const group = (b: Buyer) => b.result === 'verified' ? 2 : b.result === 'empty' ? 1 : 0;
    const search = query.trim().toUpperCase();
    const rows = buyers.filter(b => group(b) === tab && [b.citizen_id,b.seller,b.items].join(' ').toUpperCase().includes(search));
    const pages = Math.max(1, Math.ceil(rows.length / size));
    const current = Math.min(page, pages);
    const start = (current - 1) * size;
    const title = 'Konsumen Tanpa Profil';

    return <>
        <Head title={title} />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <PageHeading icon={<UserRoundSearch className="size-6" aria-hidden="true" />}
                    organization={unit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'}
                    title={title} description="Setiap Citizen ID ditampilkan sekali dari seluruh periode transaksi farmasi." />
                <Card className="gap-4 py-5">
                    <div className="flex flex-wrap items-center gap-2 px-5">
                        {['Menunggu pemeriksaan','MDT tanpa hasil','Terverifikasi tidak ada'].map((label,index) =>
                            <Button key={label} aria-pressed={tab === index} variant={tab === index ? 'default' : 'outline'}
                                onClick={() => { setTab(index); setPage(1); }}>
                                {label} ({number.format(buyers.filter(b => group(b) === index).length)})
                            </Button>)}
                        <Button className="sm:ml-auto" variant="outline" disabled={loading} onClick={refresh}><RefreshCw /> Muat ulang</Button>
                    </div>
                    <p className="px-5 text-sm text-muted-foreground">Penjual dan pembelian mengikuti transaksi terakhir. Daftar diperbarui setiap 10 detik. Periksa langsung di MDT sebelum verifikasi. {can_sync && 'Pencarian otomatis mengutamakan petugas farmasi.'}</p>
                    {error && <p role="alert" className="px-5 text-destructive">{error}</p>}
                    <div className="flex flex-wrap items-center gap-3 px-5">
                        <Input type="search" className="max-w-sm" placeholder="Cari ID, penjual, atau barang" aria-label="Cari ID, penjual, atau barang"
                            value={query} onChange={e => { setQuery(e.target.value); setPage(1); }} />
                        <span role="status" className="text-muted-foreground text-sm">{number.format(rows.length)} konsumen</span>
                    </div>
                    <Table>
                        <TableHeader><TableRow>
                            <TableHead className="pl-5">Citizen ID</TableHead>
                            <TableHead>Penjual</TableHead><TableHead>Pembelian</TableHead><TableHead>Pemeriksaan</TableHead><TableHead>Transaksi terakhir</TableHead>
                            <TableHead className="text-right">Jumlah transaksi</TableHead>
                            <TableHead className="pr-5 text-right">Tindakan</TableHead>
                        </TableRow></TableHeader>
                        <TableBody>
                            {rows.slice(start, start + size).map(b => <TableRow key={b.citizen_id}>
                                <TableCell className="select-all pl-5 font-semibold">{b.citizen_id}{b.empty_name && <div className="text-xs">Nama kosong</div>}</TableCell>
                                <TableCell>{b.seller}</TableCell><TableCell className="max-w-xs whitespace-normal">{b.items || '—'}</TableCell>
                                <TableCell>{b.result === 'empty' ? 'Otomatis · tanpa hasil' : b.reviewer || '—'}<div className="text-xs">{b.checked}</div></TableCell>
                                <TableCell>{b.latest || '—'}</TableCell>
                                <TableCell className="text-right tabular-nums">{number.format(b.purchases)}</TableCell>
                                <TableCell className="pr-5"><div className="flex justify-end gap-2">
                                    <Link className={buttonVariants({variant:'outline', size:'sm'})}
                                        href={`/dashboard/consumers?unit=${unit}&submitted=1&range=all&search=${b.citizen_id}`}>Riwayat</Link>
                                    <a className={buttonVariants({size:'sm'})} target="_blank" rel="noopener noreferrer"
                                        href={`https://mdt.imeroleplay.com/profile/${b.citizen_id}`}>Buka MDT <ExternalLink /></a>
                                    {tab !== 2 && <Button size="sm" disabled={loading} variant="outline" onClick={() => check(b.citizen_id,'verified')}>Verifikasi tidak ada</Button>}
                                    {tab !== 0 && <Button size="sm" disabled={loading} variant="outline" onClick={() => check(b.citizen_id,'retry')}>Periksa ulang</Button>}
                                </div></TableCell>
                            </TableRow>)}
                            {!rows.length && <TableRow><TableCell colSpan={7} className="py-10 text-center">
                                {search ? 'Citizen ID tidak ditemukan dalam daftar ini.' : 'Tidak ada konsumen dalam kategori ini.'}
                            </TableCell></TableRow>}
                        </TableBody>
                    </Table>
                    {pages > 1 && <nav aria-label="Halaman konsumen" className="flex flex-wrap items-center justify-end gap-3 px-5 text-sm">
                        <Button variant="outline" disabled={current === 1} onClick={() => setPage(current - 1)}>Sebelumnya</Button>
                        {current} / {pages}
                        <Button variant="outline" disabled={current === pages} onClick={() => setPage(current + 1)}>Berikutnya</Button>
                    </nav>}
                </Card>
            </main>
        </AppShell>
    </>;
}
