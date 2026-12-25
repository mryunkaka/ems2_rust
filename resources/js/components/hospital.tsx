import { usePage } from '@inertiajs/react';

type Hospital = 'roxwood' | 'alta';

export function useHospital() {
    return usePage<{ hospital?: Hospital }>().props.hospital ?? 'roxwood';
}

export function HospitalName() {
    return useHospital() === 'alta' ? 'Alta' : 'Roxwood';
}

export function HospitalPicker({ destination }: { destination: 'login' | 'register' | 'dashboard' | 'medical' | 'assistant-manager' | 'letter' }) {
    const current = useHospital();
    const { can_switch_hospital } = usePage<{ can_switch_hospital?: boolean }>().props;
    if (destination === 'dashboard' && !can_switch_hospital) return null;
    return <nav aria-label="Pilih rumah sakit" className="mx-auto flex w-fit items-center gap-1 rounded-full border bg-background p-1 text-xs font-semibold">
        {(['roxwood', 'alta'] as const).map(unit => {
            const name = unit === 'alta' ? 'Alta' : 'Roxwood';
            const style = 'rounded-full px-3 py-2';
            return unit === current
                ? <span key={unit} aria-current="true" className={style + ' bg-primary text-primary-foreground'}>{name}</span>
                : <a key={unit} href={`/hospital/${unit}/${destination}`} className={style + ' hover:bg-muted'}>{name}</a>;
        })}
    </nav>;
}
