import http from 'k6/http';
import {sleep} from 'k6';
import {Counter,Trend} from 'k6/metrics';
const pin=open('/tmp/ems-k6-pin-local'),url='http://127.0.0.1:18086';
const counters={};
for(const name of ['page_fail','login_ok','limited','login_fail','sale_redirect','sale_fail']) counters[name]=new Counter(name);
const get=new Trend('page_ms',true),login=new Trend('login_ms',true),sale=new Trend('sale_ms',true);
export const options={scenarios:{pharmacy:{executor:'per-vu-iterations',vus:Number(__ENV.SIZE),iterations:1,maxDuration:'120s'}},summaryTrendStats:['avg','p(95)','p(99)','max'],noConnectionReuse:true,maxRedirects:0};
export default function(){
 sleep(Math.random()*Number(__ENV.SPREAD));
 const id=__VU, cid='K'+String(Number(__ENV.OFFSET)+id).padStart(7,'0');
 const page=http.get(url+'/login',{timeout:'8s'});
 get.add(page.timings.duration);
 if(page.status!==200||!page.cookies['XSRF-TOKEN'])return counters.page_fail.add(1);
 function post(path,data){
 const token=http.cookieJar().cookiesForURL(url+'/')['XSRF-TOKEN'][0];
 return http.post(url+path,JSON.stringify(data),{timeout:'12s',headers:{'Content-Type':'application/json',Accept:'application/json','X-XSRF-TOKEN':decodeURIComponent(token)}})
 }
 const r=post('/login',{full_name:'Ksix Medic '+id,pin,confirm_device:true});
 login.add(r.timings.duration);
 if(r.status===429)return counters.limited.add(1);
 if(__ENV.PILOT)console.log(r.status,r.headers.Location,r.status===422?r.body.slice(0,140):'');
 if(![302,303].includes(r.status)||!r.headers.Location.includes('pharmacy-summary'))return counters.login_fail.add(1);
 counters.login_ok.add(1);
 const t=post('/dashboard/pharmacy-summary?unit=roxwood',{consumer_name:cid,package_mode:'bundle',package_main:8888,keterangan:'K6 '+cid,confirm_mdt_review:true,confirm_over_limit:true});
 sale.add(t.timings.duration);
 if(__ENV.PILOT)console.log(t.status,t.headers.Location,t.status===422?t.body.slice(0,160):'');
 counters[[302,303].includes(t.status)&&t.headers.Location.includes('pharmacy-summary')?'sale_redirect':'sale_fail'].add(1);
}
