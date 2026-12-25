import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { TableHead } from '@/components/ui/table';
import { useState } from 'react';
import { Button } from '@/components/ui/button';

type Sort = { key: string; descending: boolean } | null;
type Cell = string | number | boolean | null | undefined;

export function useTableView<T>(rows: T[], columns: Record<string, (row: T) => Cell>, initialSize: number, initialSort: Sort = null) {
    const [sort, setSort] = useState<Sort>(initialSort);
    const [page, setPage] = useState(1);
    const [size, setSize] = useState(initialSize);
    const sorted = [...rows];
    if (sort && columns[sort.key]) {
        const get = columns[sort.key];
        sorted.sort((a, b) => {
            const x = get(a), y = get(b);
            const comparison = typeof x === 'number' && typeof y === 'number' ? x - y :
                String(x ?? '').localeCompare(String(y ?? ''), 'id', { numeric: true, sensitivity: 'base' });
            return sort.descending ? -comparison : comparison;
        });
    }
    const pages = Math.max(1, Math.ceil(sorted.length / size));
    const current = Math.min(page, pages);
    return {
        sort, page: current, pages, size, total: sorted.length,
        rows: sorted.slice((current - 1) * size, current * size),
        reset: () => setPage(1),
        changeSort: (key: string) => {
            setSort(previous => ({ key, descending: previous?.key === key ? !previous.descending : false }));
            setPage(1);
        },
        setPage,
        setSize: (value: number) => { setSize(value); setPage(1); },
    };
}

export function SortHeading({ label, column, sort, onSort }: {
    label: string; column?: string; sort: Sort; onSort: (key: string) => void;
}) {
    const selected = column && sort?.key === column;
    return <TableHead scope="col" className="whitespace-nowrap p-3"
        aria-sort={selected ? sort?.descending ? 'descending' : 'ascending' : undefined}>
        {column ? <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-left inline-flex items-center gap-1.5 font-medium"
            onClick={() => onSort(column)}>{label}<span aria-hidden="true" className="text-muted-foreground text-xs">
                {selected ? sort?.descending ? <SortArrowDown aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUp aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span></Button> : label}
    </TableHead>;
}

export function PageSizeSelect({ value, onChange }: { value: number; onChange: (size: number) => void }) {
    return (
        <Select value={String(value)} onValueChange={next => { if (next) onChange(Number(next)); }}>
            <SelectTrigger size="sm" aria-label="Jumlah baris per halaman">
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                {[10, 25, 50, 100].map(size => <SelectItem key={size} value={String(size)}>{size}</SelectItem>)}
            </SelectContent>
        </Select>
    );
}

export function TablePagination({ page, pages, size, total, setPage, setSize }: {
    page: number; pages: number; size: number; total: number;
    setPage: (page: number) => void; setSize: (size: number) => void;
}) {
    return <div className="flex flex-wrap items-center justify-between gap-3 text-sm">
        <label className="flex items-center gap-2">Tampilkan
            <PageSizeSelect value={size} onChange={setSize} /> data
        </label>
        <div className="flex flex-wrap items-center gap-2">
            <span className="text-muted-foreground">Halaman {page} dari {pages} · {total} data</span>
            <Button type="button" variant="outline" size="sm" disabled={page <= 1} onClick={() => setPage(page - 1)}>Sebelumnya</Button>
            <Button type="button" variant="outline" size="sm" disabled={page >= pages} onClick={() => setPage(page + 1)}>Berikutnya</Button>
        </div>
    </div>;
}

export function useSearchableTable<T>(
    rows: T[],
    columns: Record<string, (row: T) => Cell>,
    label: string,
    extra?: (row: T) => Cell[],
    initialSort: Sort = null,
    initialSize = 10,
) {
    const [query, setQuery] = useState('');
    const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const filtered = terms.length ? rows.filter(row => {
        const text = [...Object.values(columns).map(value => value(row)), ...(extra?.(row) ?? [])].join(' ').toLowerCase();
        return terms.every(term => text.includes(term));
    }) : rows;
    const view = useTableView(filtered, columns, initialSize, initialSort);
    const controls = <div className="mb-3 space-y-3">
        <Input type="search" aria-label={label} placeholder={label} value={query}
            onChange={event => { setQuery(event.target.value); view.reset(); }} />
        <TablePagination {...view} />
    </div>;
    const heading = (title:string) => <SortHeading key={title} label={title}
        column={Object.hasOwn(columns,title) ? title : undefined} sort={view.sort} onSort={view.changeSort} />;
    const sortControls = <div className="flex flex-wrap items-center gap-2 text-sm">
        <span>Urutkan</span>
        {Object.keys(columns).map(key=><Button key={key} type="button" size="sm" variant="outline"
            aria-pressed={view.sort?.key===key} onClick={()=>view.changeSort(key)}>
            {key}{view.sort?.key===key && (view.sort.descending?' ↓':' ↑')}
        </Button>)}
    </div>;
    return { ...view, controls, heading, sortControls, offset: (view.page - 1) * view.size, filtered };
}
