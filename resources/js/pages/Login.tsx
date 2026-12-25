import { Link, router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import { Auth } from '@/components/auth/auth';
import { NoiseTexture } from '@/components/auth/noise-texture';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

export default function Login() {
    const { pending_legacy } = usePage<{ pending_legacy?: boolean }>().props;
    const [processing, setProcessing] = useState(false);
    function resolveLegacyLogin(confirm: boolean) {
        if (processing) return;
        setProcessing(true);
        router.post('/auth/login_process.php', { force_login: confirm ? '1' : '0' }, {
            onFinish: () => setProcessing(false),
        });
    }
    return (
        <>
            <Dialog open={!!pending_legacy} onOpenChange={open => { if (!open) resolveLegacyLogin(false); }}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Confirm device sign-in</DialogTitle>
                        <DialogDescription>Akun sedang aktif di perangkat lain. Melanjutkan akan mengakhiri sesi sebelumnya.</DialogDescription>
                    </DialogHeader>
                    <DialogFooter>
                        <Button variant="outline" disabled={processing} onClick={() => resolveLegacyLogin(false)}>Batal</Button>
                        <Button disabled={processing} onClick={() => resolveLegacyLogin(true)}>Lanjutkan</Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
            <div className="bg-background relative min-h-svh w-full min-w-full overflow-hidden">
                <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden">
                    <NoiseTexture
                        className="text-foreground/[0.015] dark:text-foreground/[0.03]"
                        frequency={0.5}
                        octaves={5}
                        slope={0.08}
                        noiseOpacity={0.28}
                    />
                </div>

                <div className="relative z-10 min-h-svh min-w-full">
                    <Auth />
                    <div className="flex flex-wrap justify-center gap-4 px-4 pb-4 text-sm">
                        <Link href="/public/letter-request" className="text-muted-foreground underline">Form Pertemuan Instansi</Link>
                        <Link href="/public/recruitment/medical" className="text-muted-foreground underline">Recruitment Medis</Link>
                        <Link href="/public/recruitment/assistant-manager" className="text-muted-foreground underline">Recruitment Asisten Manager</Link>
                    </div>
                </div>
            </div>
        </>
    );
}
