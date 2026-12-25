import http from 'k6/http';
import {sleep} from 'k6';
import {Counter,Trend} from 'k6/metrics';
const url='http://127.0.0.1:18086/public/letter-request';
const counts={};
for(const key of ['saved','limited','invalid','csrf','failed','page_error']) counts[key]=new Counter(key);
const latency=new Trend('form_ms',true);
export const options={scenarios:{letters:{executor:'per-vu-iterations',vus:Number(__ENV.SIZE),iterations:1,maxDuration:'45s'}},summaryTrendStats:['avg','p(95)','p(99)','max'],maxRedirects:0};
export default function(){
 sleep(Math.random()*Number(__ENV.SPREAD));
 const page=http.get(url,{timeout:'8s'});
 const token=page.cookies['XSRF-TOKEN']?.[0]?.value;
 if(page.status!==200||!token){counts.page_error.add(1);return}
 sleep(0.5);
 const r=http.post(url,JSON.stringify({institution_name:'K6Lab',sender_name:'K6 '+__ENV.RUN+' '+__VU,sender_phone:'00000000',target_user_id:990001,appointment_date:'2027-01-15',appointment_time:'10:00',meeting_topic:'Staging'}),{headers:{'Content-Type':'application/json',Accept:'application/json','X-XSRF-TOKEN':decodeURIComponent(token)},timeout:'8s'});
 latency.add(r.timings.duration);
 const key=({302:'saved',303:'saved',429:'limited',419:'csrf',422:'invalid'})[r.status]||'failed';
 counts[key].add(1);
 if(__VU===1)console.log('HTTP '+r.status+(r.status===422? r.body.slice(0,160):''));
}
