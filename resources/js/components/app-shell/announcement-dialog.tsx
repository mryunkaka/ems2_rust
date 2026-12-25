import { usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type Announcement = { id: number; title: string; message: string; frequency: string };

export function AnnouncementDialog() {
    const { props, url } = usePage<{ active_announcements?: Announcement[] }>();
    const [closed, setClosed] = useState<number[]>([]);
    useEffect(() => { setClosed([]); }, [url, props.active_announcements]);
    const current = props.active_announcements?.find(a => !closed.includes(a.id));
    useEffect(() => {
        if (!current) window.dispatchEvent(new Event('ems-announcements-finished'));
    }, [current]);
    function dismiss() {
        if (current) setClosed(ids => [...ids, current.id]);
    }
    return <Dialog open={!!current} onOpenChange={open => { if (!open) dismiss(); }}>
        <DialogContent><DialogHeader><DialogTitle>{current?.title}</DialogTitle>
            <DialogDescription className="sr-only">Pengumuman EMS</DialogDescription></DialogHeader>
            <p className="max-h-[60dvh] overflow-y-auto whitespace-pre-line text-sm">{current?.message}</p>
        <DialogFooter><Button onClick={dismiss}>Tutup</Button></DialogFooter>
        </DialogContent>
    </Dialog>;
}
