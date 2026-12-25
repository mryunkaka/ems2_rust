import { useHospital } from '@/components/hospital';
import { Head } from '@inertiajs/react';
import { ExternalLink, Globe } from 'lucide-react';

import { buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

export default function PortalRelocation() {
    const alta = useHospital() === 'alta';
    const name = alta ? 'Alta' : 'Roxwood';
    const portalUrl = alta ? window.location.origin + '/hospital/alta/login' : 'https://roxwoodhospitalime.my.id/';
    return <main className="bg-background flex min-h-svh items-center justify-center p-4 sm:p-8">
        <Head title={`Website ${name} Pindah`} />
        <Card className="w-full max-w-xl">
            <CardContent>
                <span className="bg-primary/10 text-primary mb-2 flex size-11 items-center justify-center rounded-xl"><Globe className="size-5" /></span>
                <h1 className="text-xl font-semibold">Lanjut ke Website Baru {name}</h1>
                <p className="text-muted-foreground text-sm">Portal lama sudah tidak digunakan sebagai akses utama. Buka portal baru melalui tautan resmi berikut.</p>
            </CardContent>
            <CardContent className="space-y-4">
                <div className="bg-muted rounded-xl p-4"><p className="text-muted-foreground text-sm">Tautan resmi</p>
                    <p className="break-all font-medium">{portalUrl}</p></div>
                <a href={portalUrl} target="_blank" rel="noopener noreferrer" className={buttonVariants()}>
                    Buka Website Baru <ExternalLink className="size-4" />
                </a>
                <p className="text-muted-foreground text-sm">Perbarui bookmark Anda agar mengarah ke domain baru.</p>
            </CardContent>
        </Card>
    </main>;
}
