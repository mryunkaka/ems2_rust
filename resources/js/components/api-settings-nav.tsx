import { Link, usePage } from '@inertiajs/react';

export function ApiSettingsNav() {
    const current = usePage().url.split('?')[0];
    return <nav aria-label="Pengaturan API" className="flex flex-wrap gap-2 border-b pb-3">
        {[
            ['/dashboard/api-controls', 'Koneksi API'],
            ['/dashboard/ocr-api-status', 'Kunci OCR'],
            ['/dashboard/ai-settings', 'Model AI'],
            ['/dashboard/medical-center-monitoring', 'Monitor rekam medis'],
        ].map(([href, label]) => <Link key={href} href={href} aria-current={current === href ? 'page' : undefined}
            className="rounded-full px-4 py-2 text-sm font-medium hover:bg-muted aria-[current=page]:bg-primary aria-[current=page]:text-primary-foreground">
            {label}
        </Link>)}
    </nav>;
}
