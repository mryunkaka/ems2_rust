import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

type Choice = { value: string; label: string };

export function ChoiceField({ label, value, options, placeholder, required, disabled, onChange }: {
    label: string;
    value: string;
    options: Choice[];
    placeholder?: string;
    required?: boolean;
    disabled?: boolean;
    onChange: (value: string) => void;
}) {
    return <Select items={options} value={value || null} required={required} disabled={disabled}
        onValueChange={next => { if (next !== null && next !== value) onChange(next); }}>
        <SelectTrigger aria-label={label} className="w-full min-w-0"><SelectValue placeholder={placeholder} /></SelectTrigger>
        <SelectContent>
            {options.map(option => <SelectItem key={option.value} value={option.value}>{option.label}</SelectItem>)}
        </SelectContent>
    </Select>;
}

export const dateRanges = [
    { value: 'today', label: 'Hari Ini' },
    { value: 'yesterday', label: 'Kemarin' },
    { value: 'last7', label: '7 Hari Terakhir' },
    { value: 'week1', label: '3 Minggu Lalu' },
    { value: 'week2', label: '2 Minggu Lalu' },
    { value: 'week3', label: 'Minggu Lalu' },
    { value: 'week4', label: 'Minggu Ini' },
    { value: 'month1', label: 'Bulan Ini' },
    { value: 'custom', label: 'Custom' },
];

export const hospitalUnits = [{ value: 'roxwood', label: 'Roxwood' }, { value: 'alta', label: 'Alta' }];
