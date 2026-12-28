import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';

type MedicIdentityProps = {
    name: string | null;
    photo: string | null;
    detail: string;
    rank?: number;
};

export function MedicIdentity({ name, photo, detail, rank }: MedicIdentityProps) {
    if (!name) return <p className="text-muted-foreground py-2 text-sm">Belum ada transaksi</p>;

    const initials = name.replace(/^dr\.?\s+/i, '').split(',')[0].trim().split(/\s+/)
        .slice(0, 2).map(part => part[0]).join('').toUpperCase();

    return (
        <div className="flex min-w-0 items-center gap-3">
            <div className="relative shrink-0">
                <Avatar size="lg">
                    {photo && <AvatarImage src={photo} alt="" />}
                    <AvatarFallback className="bg-muted text-xs font-semibold">{initials}</AvatarFallback>
                </Avatar>
                {rank && (
                    <span className={`ring-card absolute -right-1 -bottom-1 grid size-5 place-items-center rounded-full text-[11px] font-semibold ring-2 ${rank === 1 ? 'bg-primary text-primary-foreground' : 'bg-secondary text-secondary-foreground'}`}>
                        {rank}
                    </span>
                )}
            </div>
            <div className="min-w-0 flex-1 text-sm [overflow-wrap:anywhere]">
                <p className="font-semibold">{name}</p>
                <p className="text-muted-foreground tabular-nums">{detail}</p>
            </div>
        </div>
    );
}
