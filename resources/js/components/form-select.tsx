import { Children, Fragment, isValidElement, type ReactNode } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { cn } from '@/lib/utils';

type Option = { value: string; label: ReactNode; disabled?: boolean };
function optionsOf(children: ReactNode): Option[] {
    return Children.toArray(children).flatMap((child): Option[] => {
        if (!isValidElement<{ value?: string | number; children?: ReactNode; disabled?: boolean }>(child)) return [];
        if (child.type === Fragment) return optionsOf(child.props.children);
        const { value, children: label, disabled } = child.props;
        return [{ value: String(value ?? Children.toArray(label).join('')), label, disabled }];
    });
}

export function FormSelect({ children, value, defaultValue, onValueChange, className, required, disabled, name, id, 'aria-label': label }: {
    children: ReactNode; value?: string | number | null; defaultValue?: string | number;
    onValueChange?: (value: string) => void; className?: string; required?: boolean;
    disabled?: boolean; name?: string; id?: string; 'aria-label'?: string;
}) {
    const options = optionsOf(children);
    const empty = options.find(option => option.value === '');
    const normalize = (v: string | number | null) => required && !String(v ?? '') ? null : String(v ?? '');
    const selection = value === undefined
        ? { defaultValue: normalize(defaultValue ?? options[0]?.value ?? '') }
        : { value: normalize(value) };
    return <Select {...selection} items={options} name={name} disabled={disabled} required={required}
        onValueChange={next => { if (next != null) onValueChange?.(next); }}>
        <SelectTrigger id={id} aria-label={label} className={cn('w-full min-w-0', className, 'flex')}>
            <SelectValue placeholder={empty?.label ?? 'Pilih'} />
        </SelectTrigger>
        <SelectContent>{options.map((option, index) =>
            <SelectItem key={index} value={option.value} disabled={option.disabled || (required && !option.value)}>{option.label}</SelectItem>
        )}</SelectContent>
    </Select>;
}
