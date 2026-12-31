import { ApiSettingsNav } from '@/components/api-settings-nav';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useEffect } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Settings={provider:string;enabled:boolean;custom_provider:string;custom_base_url:string|null;custom_default_model:string|null;default_model:string;summary_model:string;interview_question_model:string;criteria_scoring_model:string;temperature:string;top_p:string;top_k:number;max_output_tokens:number;timeout_seconds:number;daily_request_limit:number;concurrent:number;queue_size:number;has_gemini_key:boolean;has_custom_key:boolean};
type QueueEntry={requester:string;feature:string;time:string|null};
type Monitor={queued:number;running:number;failed:number;active_jobs:QueueEntry[];waiting_jobs:QueueEntry[];today_usage:number;updated:string|null;templates:{feature:string;title:string;version:string;active:boolean}[];connection_test:{status:string;error:string|null}|null};
export default function AiSettings({settings:s,encryption_ready,monitor:m}:{settings:Settings;encryption_ready:boolean;monitor:Monitor}) {
    const {status}=usePage<{status?:string}>().props;
    useEffect(() => {
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') router.reload({ only: ['monitor'] });
        }, 15000);
        return () => window.clearInterval(timer);
    }, []);
    const initial=(s:Settings)=>({provider:s.provider,enabled:s.enabled?'1':'0',custom_provider:s.custom_provider,custom_base_url:s.custom_base_url??'',
        custom_default_model:s.custom_default_model??'',default_model:s.default_model,summary_model:s.summary_model,
        interview_question_model:s.interview_question_model,criteria_scoring_model:s.criteria_scoring_model,
        temperature:s.temperature,top_p:s.top_p,top_k:s.top_k,max_output_tokens:s.max_output_tokens,
        timeout_seconds:s.timeout_seconds,daily_request_limit:s.daily_request_limit,concurrent:s.concurrent,queue_size:s.queue_size,
        gemini_api_key:'',custom_api_key:''});
    const form=useForm(initial(s));
    const custom=form.data.provider==='openai_compatible';
    const models=['gemini-2.5-flash','gemini-2.5-pro','gemini-2.5-flash-lite','gemini-3.5-flash-lite'];
    const modelFields=[['default_model','Model Gemini'],['summary_model','Model Ringkasan'],['interview_question_model','Model Wawancara'],['criteria_scoring_model','Model Penilaian']] as const;
    const numbers=[['top_k','Top K',1,100],['max_output_tokens','Maksimum Token',128,8192],['timeout_seconds','Batas Waktu (detik)',5,120],
        ['daily_request_limit','Batas harian (0 = tanpa batas harian)',0,5000],['queue_size','Ukuran Antrean',10,200]] as const;
    const apiKey=custom?'custom_api_key':'gemini_api_key';
    const stored=custom?s.has_custom_key:s.has_gemini_key;
    return <><Head title="AI Settings" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <ApiSettingsNav />
        <header><h1 className="text-2xl font-semibold">AI Settings</h1><p className="text-muted-foreground text-sm">Atur provider dan parameter layanan AI.</p></header>
        {status&&<p role="status">{status}</p>}
        <Card><CardContent><form className="space-y-4" onSubmit={e=>{e.preventDefault();form.transform(data=>({...data,gemini_api_key:custom?'':data.gemini_api_key,custom_api_key:custom?data.custom_api_key:'',
                ...(!custom ? {custom_provider:s.custom_provider,custom_base_url:s.custom_base_url??'',custom_default_model:s.custom_default_model??''}
                    : {default_model:s.default_model,summary_model:s.summary_model,interview_question_model:s.interview_question_model,criteria_scoring_model:s.criteria_scoring_model})}));
            form.post('/dashboard/ai-settings',{onSuccess:page=>{
                const saved=initial(page.props.settings as Settings);
                form.setData(saved);
                form.setDefaults(saved);
            }});}}>
            <div className="grid gap-4 sm:grid-cols-2">
                <label className="grid gap-1 text-sm">Provider<FormSelect className={nativeSelectClass()} value={form.data.provider} onValueChange={selectedValue => form.setData('provider',selectedValue)}>
                    <option value="gemini">Gemini</option><option value="openai_compatible">OpenAI Compatible</option></FormSelect></label>
                <label className="grid gap-1 text-sm">Status<FormSelect className={nativeSelectClass()} value={form.data.enabled} onValueChange={selectedValue => form.setData('enabled',selectedValue)}>
                    <option value="1">Aktif</option><option value="0">Nonaktif</option></FormSelect></label>
                {custom ? <>
                    <label className="grid gap-1 text-sm">Nama Provider<Input required maxLength={100} value={form.data.custom_provider} onChange={e=>form.setData('custom_provider',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Base URL provider<Input required type="url" maxLength={255} value={form.data.custom_base_url} onChange={e=>form.setData('custom_base_url',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Model Provider<Input required maxLength={100} value={form.data.custom_default_model} onChange={e=>form.setData('custom_default_model',e.target.value)} /></label>
                </> : <>
                    <label className="grid gap-1 text-sm">Base URL Gemini<Input readOnly value="https://generativelanguage.googleapis.com/v1beta" /></label>
                    {modelFields.map(([k,l])=><label key={k} className="grid gap-1 text-sm">{l}
                        <FormSelect required className={nativeSelectClass()} value={form.data[k]} onValueChange={value=>form.setData(k,value)}>
                            {[...new Set([...models,s[k]])].filter(Boolean).map(model=><option key={model} value={model}>{model}</option>)}
                        </FormSelect></label>)}
                </>}
                <label className="grid gap-1 text-sm">Kunci {custom?'Provider':'Gemini'}
                    <Input key={apiKey} type="password" maxLength={512} autoComplete="new-password" disabled={!encryption_ready}
                        placeholder={stored?'Tersimpan, kosongkan untuk mempertahankan':''}
                        value={form.data[apiKey]} onChange={e=>form.setData(apiKey,e.target.value)} /></label>
                {([['temperature','Temperature',2],['top_p','Top P',1]] as const).map(([k,l,max])=>
                    <label key={k} className="grid gap-1 text-sm">{l}<Input required type="number" step="0.01" min={0} max={max} value={form.data[k]} onChange={e=>form.setData(k,e.target.value)} /></label>)}
                <label className="grid gap-1 text-sm">Permintaan Bersamaan
                    <FormSelect className={nativeSelectClass()} value={String(form.data.concurrent)} onValueChange={v=>form.setData('concurrent',Number(v))}>
                        {[1,2,3].map(n=><option key={n} value={n}>{n}</option>)}
                    </FormSelect></label>
                {numbers.map(([k,l,min,max])=><label key={k} className="grid gap-1 text-sm">{l}
                    <Input required type="number" min={min} max={max} value={form.data[k] ?? ''} onChange={e=>form.setData(k,Number(e.target.value))} /></label>)}
            </div>
            {!encryption_ready&&<p className="text-muted-foreground text-sm">Konfigurasi enkripsi server diperlukan untuk mengganti kunci API.</p>}
            {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
            <Button type="submit" disabled={form.processing}>Simpan Pengaturan</Button>
        </form></CardContent></Card>
        <div className="grid gap-4 lg:grid-cols-2">
            <Card><CardContent className="space-y-3"><h2 className="font-semibold">Antrean AI</h2>
                <p className="text-sm">Menunggu <strong>{m.queued}</strong> · Berjalan <strong>{m.running}</strong> · Gagal <strong>{m.failed}</strong></p>
                {m.active_jobs.length ? <ul className="list-disc space-y-1 pl-5 text-sm">{m.active_jobs.map((job,i)=><li key={i}>{job.requester} — {job.feature}</li>)}</ul> : <p className="text-muted-foreground text-sm">Tidak ada pekerjaan AI aktif saat ini.</p>}
                {m.waiting_jobs.length > 0 && <div className="space-y-1 text-sm"><h3 className="font-medium">Menunggu</h3><ol className="list-decimal pl-5">{m.waiting_jobs.map((job,i)=><li key={i}>{job.requester} — {job.feature}</li>)}</ol></div>}
            </CardContent></Card>
            <Card><CardContent className="space-y-2 text-sm"><h2 className="font-semibold">Status</h2>
                <p>Provider aktif <strong>{s.provider === 'gemini' ? 'Gemini' : s.custom_provider}</strong></p>
                <p>Status AI <strong>{s.enabled ? 'Aktif' : 'Nonaktif'}</strong></p>
                <p>Request hari ini <strong>{m.today_usage} {s.daily_request_limit === 0 ? '· Tanpa batas harian' : '/ ' + s.daily_request_limit}</strong></p>
                <p>Model default <strong>{s.provider === 'gemini' ? s.default_model : s.custom_default_model}</strong></p>
                <p>Terakhir diperbarui <strong>{m.updated ?? '—'}</strong></p>
                <Button type="button" disabled={form.processing || form.isDirty || !s.enabled || m.connection_test?.status === 'queued' || m.connection_test?.status === 'running'}
                    onClick={()=>router.post('/dashboard/ai-settings/connection-test', {}, {preserveScroll:true})}>Uji Koneksi Provider Tersimpan</Button>
                {form.isDirty && <p className="text-muted-foreground">Simpan perubahan sebelum menguji koneksi.</p>}
                {m.connection_test && <p role="status">Uji terakhir: {({queued:'Menunggu',running:'Berjalan',completed:'Berhasil',failed:'Gagal'} as Record<string,string>)[m.connection_test.status] ?? m.connection_test.status}{m.connection_test.error && ` · ${m.connection_test.error}`}</p>}
            </CardContent></Card>
            <Card><CardContent className="space-y-3"><h2 className="font-semibold">Prompt Templates</h2>
                {m.templates.length ? m.templates.map((t,i)=><div key={i} className="rounded-lg border p-3 text-sm"><p className="font-medium">{t.title}</p><p className="text-muted-foreground">{t.feature} · {t.version} · {t.active ? 'Aktif' : 'Nonaktif'}</p></div>) : <p className="text-muted-foreground text-sm">Belum ada template.</p>}
            </CardContent></Card>
        </div>
    </main></AppShell></>;
}
