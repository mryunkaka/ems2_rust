import type { ReactNode } from 'react';

import { Google } from '@/components/ui/svgs/google';

export type AuthProvider = {
    id: string;
    label: string;
    logo: ReactNode;
};

export const AUTH4_PROVIDERS: AuthProvider[] = [
    {
        id: 'google',
        label: 'Google',
        logo: <Google aria-hidden="true" data-icon="inline-start" />,
    },
];
