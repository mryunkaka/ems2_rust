import { Button } from '@/components/ui/button';
import { useEffect, useRef, useState } from 'react';

type YoutubePlayer = {
    destroy: () => void; playVideo: () => void; seekTo: (seconds: number, allow: boolean) => void;
    setVolume: (level: number) => void;
    getCurrentTime: () => number; getDuration: () => number;
};
type YoutubeApi = {
    Player: new (element: HTMLElement, options: {
        videoId: string; width: string; height: string;
        playerVars: Record<string, string | number>;
        events: {
            onReady: (event: { target: YoutubePlayer }) => void;
            onStateChange: (event: { data: number; target: YoutubePlayer }) => void;
            onAutoplayBlocked: () => void;
            onError: () => void;
        };
    }) => YoutubePlayer;
};
type YoutubeWindow = Window & { YT?: YoutubeApi; onYouTubeIframeAPIReady?: () => void };
let youtubeReady: Promise<YoutubeApi> | undefined;

function loadYoutube() {
    const win = window as YoutubeWindow;
    if (win.YT?.Player) return Promise.resolve(win.YT);
    if (!youtubeReady) {
        youtubeReady = new Promise((resolve, reject) => {
            const previous = win.onYouTubeIframeAPIReady;
            win.onYouTubeIframeAPIReady = () => {
                previous?.();
                if (win.YT?.Player) resolve(win.YT);
                else reject(new Error('YouTube tidak tersedia.'));
            };
            const script = document.createElement('script');
            script.src = 'https://www.youtube.com/iframe_api';
            script.onerror = () => { youtubeReady = undefined; script.remove(); reject(new Error('YouTube tidak tersedia.')); };
            document.head.appendChild(script);
        });
    }
    return youtubeReady;
}

export type MusicTrack = { id: number; name: string; url: string; title: string; source: string; youtube_id: string | null };

export function SharedMusicPlayer({ track, started, offset, volume, onEnded, onError }: {
    track: MusicTrack; started: number; offset: number; volume: number;
    onEnded: (duration: number) => void; onError: (message: string) => void;
}) {
    const audio = useRef<HTMLAudioElement>(null);
    const youtube = useRef<HTMLDivElement>(null);
    const player = useRef<YoutubePlayer | null>(null);
    const volumeRef = useRef(volume);
    useEffect(() => {
        volumeRef.current = volume;
        if (audio.current) audio.current.volume = volume / 100;
        player.current?.setVolume?.(volume);
    }, [volume]);
    const latest = useRef({ started, offset, onEnded, onError });
    const [blocked, setBlocked] = useState(false);
    useEffect(() => { latest.current = { started, offset, onEnded, onError }; }, [started, offset, onEnded, onError]);
    const seconds = () => Math.max(0, (Date.now() + latest.current.offset - latest.current.started) / 1000);

    useEffect(() => {
        if (track.source !== 'youtube' || !track.youtube_id || !youtube.current) return;
        let disposed = false;
        const host = youtube.current;
        const element = document.createElement('div');
        host.appendChild(element);
        void loadYoutube().then(api => {
            if (disposed) return;
            player.current = new api.Player(element, {
                videoId: track.youtube_id!, width: '100%', height: '200',
                playerVars: { playsinline: 1, origin: window.location.origin, start: Math.floor(seconds()) },
                events: {
                    onReady: event => { if (!disposed) { event.target.setVolume?.(volumeRef.current); event.target.seekTo(seconds(), true); event.target.playVideo(); } },
                    onStateChange: event => {
                        if (disposed) return;
                        if (event.data === 1) setBlocked(false);
                        if (event.data === 0) latest.current.onEnded(Math.round(event.target.getDuration()));
                    },
                    onAutoplayBlocked: () => { if (!disposed) setBlocked(true); },
                    onError: () => { if (!disposed) latest.current.onError('Video YouTube tidak dapat diputar.'); },
                },
            });
        }).catch(() => { if (!disposed) latest.current.onError('Pemutar YouTube tidak dapat dimuat.'); });
        return () => { disposed = true; player.current?.destroy(); player.current = null; host.replaceChildren(); };
    }, [track.id, track.source, track.youtube_id]);

    useEffect(() => {
        const sync = () => {
            const media = audio.current;
            if (document.hidden) {
                if (media) media.playbackRate = 1;
                return;
            }
            const target = seconds();
            if (media && Number.isFinite(media.duration) && !media.paused && !media.seeking) {
                const drift = media.currentTime - target;
                if (Math.abs(drift) > 1.2) {
                    media.playbackRate = 1;
                    media.currentTime = Math.min(target, media.duration);
                } else {
                    media.playbackRate = Math.abs(drift) <= 0.18 ? 1 : drift < 0 ? 1.04 : 0.96;
                }
            }
            if (player.current) {
                try {
                    if (Math.abs(player.current.getCurrentTime() - target) > 1.2) player.current.seekTo(target, true);
                } catch { /* The embedded player may still be loading. */ }
            }
        };
        const timer = window.setInterval(sync, 2500);
        document.addEventListener('visibilitychange', sync);
        sync();
        return () => {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', sync);
        };
    }, [started, offset, track.id]);

    if (track.source === 'audio') return <div>
        <audio controls aria-label="Pemutar audio lokal" className="w-full" ref={audio} src={track.url} preload="metadata"
            onLoadedMetadata={() => {
                if (!audio.current) return;
                audio.current.volume = volumeRef.current / 100;
                audio.current.currentTime = seconds();
                void audio.current.play().then(() => setBlocked(false)).catch(() => setBlocked(true));
            }}
            onPlay={e => {
                const media = e.currentTarget;
                if (Number.isFinite(media.duration) && Math.abs(media.currentTime - seconds()) > 1.2) {
                    media.currentTime = Math.min(seconds(), media.duration);
                }
            }}
            onEnded={e => latest.current.onEnded(Math.round(e.currentTarget.duration))}
            onError={() => latest.current.onError('Audio tidak dapat diputar.')} />
        {blocked && <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 bg-background border-border rounded-xl border p-3 text-sm" onClick={() => {
            if (audio.current) { audio.current.currentTime = seconds(); void audio.current.play().then(() => setBlocked(false)).catch(() => setBlocked(true)); }
        }}>Aktifkan audio</Button>}
    </div>;
    if (track.source === 'youtube') return <div className="overflow-hidden rounded-lg">
        <div ref={youtube} />
        {blocked && <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 bg-background border-border rounded-xl border p-3 text-sm" onClick={() => {
            if (player.current) { player.current.seekTo(seconds(), true); player.current.playVideo(); }
        }}>Aktifkan audio YouTube</Button>}
    </div>;
    if (track.source === 'spotify') {
        const id = new URL(track.url).pathname.split('/').filter(Boolean).at(-1);
        return <div className="overflow-hidden rounded-lg">
            <iframe title="Spotify player" src={`https://open.spotify.com/embed/track/${id}`} width="100%" height="152"
                allow="autoplay; clipboard-write; encrypted-media; fullscreen; picture-in-picture" />
        </div>;
    }
    return null;
}
