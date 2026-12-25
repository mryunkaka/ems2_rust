import type { ComponentProps } from 'react';
import { Textarea } from '@/components/ui/textarea';

export function ChatComposer(props: ComponentProps<typeof Textarea>) {
    return <Textarea {...props} onKeyDown={event => {
        if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
        event.preventDefault();
        if (!event.repeat) event.currentTarget.form?.requestSubmit();
    }} />;
}
