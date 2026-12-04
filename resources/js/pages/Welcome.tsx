import laravel from '../../images/laravel.svg';
import sky from '../../images/sky.webp';

interface Props {
    laravelVersion: string;
}

const docs = 'https://laravel.com/rust/docs';

export default function Welcome({ laravelVersion }: Props) {
    return (
        <>
            <div className="relative flex min-h-screen flex-col items-center justify-center overflow-hidden bg-white text-[#706f6c]">
                <div
                    aria-hidden
                    className="absolute inset-0 bg-cover bg-top bg-no-repeat opacity-20"
                    style={{ backgroundImage: `url(${sky})` }}
                />
                <div aria-hidden className="absolute inset-0 bg-gradient-to-b from-white/20 via-white/40 to-white/80" />

                <footer className="absolute inset-x-0 bottom-6 flex items-center justify-center gap-4">
                    <img
                        src={laravel}
                        alt="Laravel"
                        title={`Laravel for Rust v${laravelVersion}`}
                        className="h-6 w-auto opacity-65"
                    />
                    <a
                        href={docs}
                        target="_blank"
                        className="font-medium text-zinc-400 underline decoration-zinc-500/30 underline-offset-4 transition hover:decoration-zinc-500 text-[11px]"
                    >
                        Documentation
                    </a>
                </footer>
            </div>
        </>
    );
}
