import { Head, Link, useForm } from '@inertiajs/react';
import { useState } from 'react';
import { clearSignOutLocalState } from '@/components/app-shell/push-notifications';
import { LogOut } from 'lucide-react';

import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

export default function LogoutConfirmation() {
    const { post, processing } = useForm({});
    const [clearing, setClearing] = useState(false);
    async function signOut() {
        if (clearing || processing) return;
        setClearing(true);
        try {
            await clearSignOutLocalState();
        } finally {
            post('/auth/logout.php', { onFinish: () => setClearing(false) });
        }
    }

    return (
        <main className="bg-background flex min-h-svh items-center justify-center p-4">
            <Head title="Sign out" />
            <Card className="w-full max-w-md">
                <CardContent className="space-y-3">
                    <span className="bg-primary/10 text-primary flex size-11 items-center justify-center rounded-xl">
                        <LogOut className="size-5" />
                    </span>
                    <h1 className="text-xl font-semibold">Sign out</h1>
                    <p className="text-muted-foreground text-sm">Apakah Anda ingin mengakhiri sesi ini?</p>
                </CardContent>
                <CardContent className="flex flex-wrap gap-2">
                    <Button disabled={processing || clearing} onClick={signOut}>Sign out</Button>
                    <Link href="/dashboard" className={buttonVariants({ variant: 'outline' })}>Batal</Link>
                </CardContent>
            </Card>
        </main>
    );
}
