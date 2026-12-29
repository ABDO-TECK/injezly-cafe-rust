import http from 'k6/http';
import { check, fail, sleep } from 'k6';

const BASE_URL = (__ENV.BASE_URL || 'http://127.0.0.1:8080').replace(/\/+$/, '');
const MODE = (__ENV.K6_MODE || 'smoke').toLowerCase();
const USERNAME = __ENV.K6_USERNAME || 'admin';
const PASSWORD = __ENV.K6_PASSWORD || 'admin123';
const ALLOW_REMOTE = (__ENV.ALLOW_REMOTE || '').toLowerCase() === 'true';
const WRITE_ENABLED = (__ENV.K6_WRITE || '').toLowerCase() === 'true';

const isLocalTarget = /^https?:\/\/(127\.0\.0\.1|localhost|\[\:\:1\])(:\d+)?$/i.test(BASE_URL);
if (!isLocalTarget && !ALLOW_REMOTE) {
  throw new Error(
    `Refusing to load-test non-local target (${BASE_URL}) without ALLOW_REMOTE=true`
  );
}

const PROFILES = {
  smoke: {
    vus: 2,
    duration: '15s',
  },
  load: {
    stages: [
      { duration: '20s', target: 10 },
      { duration: '1m20s', target: 25 },
      { duration: '20s', target: 0 },
    ],
  },
  stress: {
    stages: [
      { duration: '20s', target: 10 },
      { duration: '30s', target: 50 },
      { duration: '40s', target: 100 },
      { duration: '30s', target: 0 },
    ],
  },
  spike: {
    stages: [
      { duration: '15s', target: 5 },
      { duration: '10s', target: 150 },
      { duration: '25s', target: 150 },
      { duration: '15s', target: 5 },
      { duration: '10s', target: 0 },
    ],
  },
};

const selectedProfile = PROFILES[MODE] || PROFILES.smoke;

export const options = Object.assign({}, selectedProfile, {
  thresholds: {
    http_req_duration: ['p(95)<500'],
    http_req_failed: ['rate<0.01'],
    checks: ['rate>0.99'],
  },
});

function authHeaders(token, vuId) {
  return {
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
      'X-Forwarded-For': `10.99.${Math.floor(vuId / 250) % 250}.${(vuId % 250) + 1}`,
    },
  };
}

export function setup() {
  const loginRes = http.post(
    `${BASE_URL}/api/v1/auth/login`,
    JSON.stringify({ username: USERNAME, password: PASSWORD }),
    {
      headers: {
        'Content-Type': 'application/json',
        'X-Forwarded-For': '10.99.0.1',
      },
    }
  );
  if (loginRes.status !== 200) {
    fail(`Setup login failed (${loginRes.status}): ${loginRes.body}`);
  }
  const token = loginRes.json('token');
  const params = authHeaders(token, 1);

  const branchesRes = http.get(`${BASE_URL}/api/v1/branches`, params);
  if (branchesRes.status !== 200) {
    fail(`Setup branches fetch failed (${branchesRes.status}): ${branchesRes.body}`);
  }
  const branches = branchesRes.json();
  if (!Array.isArray(branches) || branches.length === 0) {
    fail('No active branches found for load test');
  }
  const branchId = branches[0].id;

  let productId = null;
  if (WRITE_ENABLED) {
    const catRes = http.get(`${BASE_URL}/api/v1/pos/catalog?branch_id=${branchId}`, params);
    if (catRes.status === 200) {
      const products = catRes.json('products') || [];
      const simple = products.find((p) => !p.use_variants && p.availability !== false);
      if (simple) {
        productId = simple.id;
      }
    }
  }

  return { token, branchId, productId };
}

export default function (data) {
  const params = authHeaders(data.token, __VU);

  const healthRes = http.get(`${BASE_URL}/api/v1/health`);
  check(healthRes, {
    'health 200': (r) => r.status === 200,
  });

  const catRes = http.get(
    `${BASE_URL}/api/v1/pos/catalog?branch_id=${data.branchId}`,
    params
  );
  check(catRes, {
    'catalog 200': (r) => r.status === 200,
  });

  const ordersRes = http.get(
    `${BASE_URL}/api/v1/pos/orders?branch_id=${data.branchId}&limit=50`,
    params
  );
  check(ordersRes, {
    'orders 200': (r) => r.status === 200,
  });

  const kdsRes = http.get(
    `${BASE_URL}/api/v1/kds/queue?branch_id=${data.branchId}`,
    params
  );
  check(kdsRes, {
    'kds queue 200': (r) => r.status === 200,
  });

  if (WRITE_ENABLED && data.productId !== null) {
    const checkoutPayload = JSON.stringify({
      branch_id: data.branchId,
      order_type: 'takeaway',
      payment_method: 'cash',
      customer_name: `k6-vu-${__VU}`,
      items: [{ product_id: data.productId, quantity: 1 }],
    });
    const payRes = http.post(`${BASE_URL}/api/v1/pos/checkout`, checkoutPayload, params);
    check(payRes, {
      'checkout 201': (r) => r.status === 201,
    });
  }

  sleep(0.25);
}
