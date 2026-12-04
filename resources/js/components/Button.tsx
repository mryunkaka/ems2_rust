import type { ButtonHTMLAttributes } from 'react';

type ButtonVariant = 'default' | 'destructive' | 'warning' | 'success' | 'outline' | 'secondary' | 'ghost' | 'link';
type ButtonSize = 'default' | 'sm' | 'lg';

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: ButtonVariant;
    size?: ButtonSize;
    fullWidth?: boolean;
};

const variants: Record<ButtonVariant, string> = {
    default: 'bg-emerald-700 text-white shadow-sm hover:bg-emerald-800',
    destructive: 'bg-red-700 text-white shadow-sm hover:bg-red-800',
    warning: 'bg-amber-600 text-white shadow-sm hover:bg-amber-700',
    success: 'bg-emerald-700 text-white shadow-sm hover:bg-emerald-800',
    outline: 'border border-slate-300 bg-white text-slate-900 shadow-sm hover:bg-slate-50',
    secondary: 'bg-slate-100 text-slate-900 hover:bg-slate-200',
    ghost: 'text-slate-700 hover:bg-slate-100 hover:text-slate-950',
    link: 'text-sky-700 underline-offset-4 hover:underline',
};

const sizes: Record<ButtonSize, string> = {
    default: 'h-10 rounded-lg px-4 py-2',
    sm: 'h-9 rounded-md px-3 text-sm',
    lg: 'h-12 rounded-xl px-6 text-base',
};

/** Accessible button variants adapted from the Rust/UI design system for the Inertia frontend. */
export function Button({
    variant = 'default',
    size = 'default',
    fullWidth = false,
    className = '',
    type = 'button',
    ...props
}: Props) {
    const classes = [
        'inline-flex shrink-0 select-none items-center justify-center gap-2 whitespace-nowrap text-sm font-semibold transition-colors',
        'outline-none focus-visible:ring-2 focus-visible:ring-emerald-600 focus-visible:ring-offset-2',
        'disabled:pointer-events-none disabled:opacity-50 active:scale-[0.98] motion-reduce:transform-none',
        variants[variant],
        sizes[size],
        fullWidth ? 'w-full' : '',
        className,
    ]
        .filter(Boolean)
        .join(' ');

    return <button type={type} className={classes} {...props} />;
}
