import http from 'k6/http';
import { check, sleep } from 'k6';
import { Counter } from 'k6/metrics';
http.setResponseCallback(http.expectedStatuses(200, 302, 401, 419, 422, 429));

const invalidLoginResponses = new Counter('synthetic_login_responses');
export const options = {
  stages: [
    { duration: '10s', target: 1 },
    { duration: '15s', target: 10 },
    { duration: '15s', target: 25 },
    { duration: '10s', target: 0 },
  ],
  thresholds: {
    http_req_failed: ['rate<0.05'],
    http_req_duration: ['p(95)<1500'],
  },
};
const base = __ENV.BASE_URL || 'http://127.0.0.1:18086';
export default function () {
  const page = http.get(`${base}/login`, { tags: { scenario: 'login_page' } });
  check(page, { 'login page responds': r => r.status === 200 });
  const token = page.cookies['XSRF-TOKEN']?.[0]?.value;
  const cookies = {};
  if (token) cookies['XSRF-TOKEN'] = decodeURIComponent(token);
  const response = http.post(`${base}/login`, JSON.stringify({
    email: `k6-invalid-${__VU}-${__ITER}@example.invalid`,
    password: 'not-a-real-password',
  }), { headers: { 'Content-Type': 'application/json', Accept: 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) }, cookies, redirects: 0, tags: { scenario: 'synthetic_login' } });
  invalidLoginResponses.add(1, { status: String(response.status) });
  if (![302, 401, 419, 422, 429].includes(response.status)) console.log('unexpected synthetic login status=' + response.status + ' body=' + response.body.slice(0, 120));
  check(response, { 'synthetic login rejected safely': r => [302, 401, 419, 422, 429].includes(r.status) });
  sleep(1);
}
