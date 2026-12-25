import { useState } from 'react';
import { Input } from '@/components/ui/input';
import { IdentityPhotoPreview } from '@/components/identity-photo-preview';

export function IdentityPhotoField({ label, image, required, onChange, disabled }: {
    label: string;
    image: File | null;
    required: boolean;
    onChange: (image: File | null) => void;
    disabled: boolean;
}) {
    const [error, setError] = useState('');
    return <div className="min-w-0 space-y-2">
        <label className="grid gap-1.5 text-sm font-medium">{label}
            <Input type="file" disabled={disabled} required={required} accept="image/png,image/jpeg,image/webp"
                aria-invalid={!!error} onChange={event => {
                    const input = event.currentTarget;
                    const file = input.files?.[0] ?? null;
                    const invalid = file && (!file.size || file.size > 8 * 1024 * 1024 ||
                        !['image/jpeg', 'image/png', 'image/webp'].includes(file.type));
                    const message = invalid ? 'Pilih JPG, PNG, atau WebP hingga 8 MB.' : '';
                    input.setCustomValidity(message);
                    setError(message);
                    if (invalid) input.value = '';
                    onChange(invalid ? null : file);
                }} />
            <span className="text-muted-foreground text-xs">JPG, PNG, atau WebP hingga 8 MB.</span>
        </label>
        {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
        {image && <IdentityPhotoPreview image={image} label={label} />}
    </div>;
}
