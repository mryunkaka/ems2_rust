import { cn } from 'cn';

import roxwoodLogo from '../../../images/roxwood-logo.png';
import altaLogo from '../../../images/alta-logo.png';

export function AuthLogo({ className, unit = 'roxwood' }: { className?: string; unit?: 'roxwood' | 'alta' }) {
    return (
        <div
            className={cn(
                'border-border flex size-14 shrink-0 items-center justify-center overflow-hidden rounded-2xl border bg-white p-1.5 shadow-xs',
                className,
            )}
        >
            <img src={unit === 'alta' ? altaLogo : roxwoodLogo}
                alt={unit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'} className="size-full object-contain" />
        </div>
    );
}
