import http from 'k6/http';
import { check, fail, sleep } from 'k6';
import { Trend } from 'k6/metrics';

const BASE_URL = (__ENV.BASE_URL || 'http://127.0.0.1:8080').replace(/\/+$/, '');
const MODE = (__ENV.K6_MODE || 'smoke').toLowerCase();
const USERNAME = __ENV.K6_USERNAME || 'admin';
const PASSWORD = __ENV.K6_PASSWORD || 'admin123';
const ALLOW_REMOTE = (__ENV.ALLOW_REMOTE || '').toLowerCase() === 'true';
const WRITE_ENABLED = (__ENV.K6_WRITE || '').toLowerCase() === 'true';
const STAFF_PASSWORD = __ENV.K6_STAFF_PASSWORD || 'K6Pass#2026';

const isLocalTarget = /^https?:\/\/(127\.0\.0\.1|localhost|\[\:\:1\])(:\d+)?$/i.test(BASE_URL);
if (!isLocalTarget && !ALLOW_REMOTE) {
  throw new Error(
    `Refusing to load-test non-local target (${BASE_URL}) without ALLOW_REMOTE=true`
  );
}

const posLatency = new Trend('pos_latency', true);
const kdsLatency = new Trend('kds_latency', true);
const floorLatency = new Trend('floor_latency', true);
const reportsLatency = new Trend('reports_latency', true);
const checkoutLatency = new Trend('checkout_latency', true);

const PROFILES = {
  smoke: {
    vus: 4,
    duration: '15s',
  },
  load: {
    stages: [
      { duration: '15s', target: 10 },
      { duration: '45s', target: 25 },
      { duration: '15s', target: 0 },
    ],
  },
  stress: {
    stages: [
      { duration: '15s', target: 20 },
      { duration: '25s', target: 60 },
      { duration: '30s', target: 100 },
      { duration: '15s', target: 0 },
    ],
  },
  spike: {
    stages: [
      { duration: '10s', target: 5 },
      { duration: '10s', target: 150 },
      { duration: '20s', target: 150 },
      { duration: '10s', target: 5 },
      { duration: '10s', target: 0 },
    ],
  },
};

const selectedProfile = PROFILES[MODE] || PROFILES.smoke;
const p95Threshold = MODE === 'stress' || MODE === 'spike' ? 'p(95)<1500' : 'p(95)<500';

export const options = Object.assign({}, selectedProfile, {
  thresholds: {
    http_req_duration: [p95Threshold],
    http_req_failed: ['rate<0.01'],
    checks: ['rate>0.99'],
  },
});

function authHeaders(token, ipLastOctet, vuId = 1) {
  const octet3 = Math.floor(vuId / 250) % 250;
  const octet4 = ipLastOctet || ((vuId % 250) + 1);
  return {
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
      'X-Forwarded-For': `10.99.${octet3}.${octet4}`,
    },
  };
}

function loginAs(username, password, ip) {
  const res = http.post(
    `${BASE_URL}/api/v1/auth/login`,
    JSON.stringify({ username, password }),
    {
      headers: {
        'Content-Type': 'application/json',
        'X-Forwarded-For': ip,
      },
    }
  );
  if (res.status !== 200) {
    fail(`Setup login failed for ${username} (${res.status}): ${res.body}`);
  }
  return res.json('token');
}

function ensureStaffUser(ownerToken, existingUsernames, spec, branchId) {
  if (existingUsernames.has(spec.username)) {
    return;
  }
  const createRes = http.post(
    `${BASE_URL}/api/v1/owner/users`,
    JSON.stringify({
      username: spec.username,
      password: STAFF_PASSWORD,
      name: spec.name,
      role: spec.role,
      branch_id: branchId,
    }),
    authHeaders(ownerToken, 2, 0)
  );
  if (createRes.status !== 201 && createRes.status !== 409 && createRes.status !== 422) {
    fail(`Failed creating ${spec.username} (${createRes.status}): ${createRes.body}`);
  }
}

export function setup() {
  const ownerToken = loginAs(USERNAME, PASSWORD, '10.99.0.1');
  const ownerParams = authHeaders(ownerToken, 1, 0);

  const branchesRes = http.get(`${BASE_URL}/api/v1/branches`, ownerParams);
  if (branchesRes.status !== 200) {
    fail(`Setup branches fetch failed (${branchesRes.status}): ${branchesRes.body}`);
  }
  const branchesBody = branchesRes.json();
  const branches = Array.isArray(branchesBody)
    ? branchesBody
    : Array.isArray(branchesBody && branchesBody.branches)
      ? branchesBody.branches
      : [];
  if (branches.length === 0) {
    fail(`No active branches found for load test: ${branchesRes.body}`);
  }
  const branchId = branches[0].id;

  const usersRes = http.get(`${BASE_URL}/api/v1/owner/users`, ownerParams);
  const existingUsernames = new Set();
  if (usersRes.status === 200) {
    const usersBody = usersRes.json();
    const users = Array.isArray(usersBody)
      ? usersBody
      : Array.isArray(usersBody && usersBody.users)
        ? usersBody.users
        : [];
    for (const u of users) {
      if (u && u.username) {
        existingUsernames.add(String(u.username));
      }
    }
  }

  const staffSpecs = [
    { username: 'k6_manager', role: 'branch_manager', name: 'K6 Branch Manager' },
    { username: 'k6_cashier', role: 'cashier', name: 'K6 Cashier' },
    { username: 'k6_waiter', role: 'waiter', name: 'K6 Waiter' },
    { username: 'k6_barista', role: 'employee', name: 'K6 Barista' },
  ];
  for (const spec of staffSpecs) {
    ensureStaffUser(ownerToken, existingUsernames, spec, branchId);
  }

  const tokens = {
    owner: ownerToken,
    manager: loginAs('k6_manager', STAFF_PASSWORD, '10.99.0.10'),
    cashier: loginAs('k6_cashier', STAFF_PASSWORD, '10.99.0.11'),
    waiter: loginAs('k6_waiter', STAFF_PASSWORD, '10.99.0.12'),
    barista: loginAs('k6_barista', STAFF_PASSWORD, '10.99.0.13'),
  };

  let productId = null;
  if (WRITE_ENABLED) {
    const cashierParams = authHeaders(tokens.cashier, 11, 0);
    const catRes = http.get(`${BASE_URL}/api/v1/pos/catalog?branch_id=${branchId}`, cashierParams);
    if (catRes.status === 200) {
      const products = catRes.json('products') || [];
      const simple = products.find(
        (p) => !p.use_variants && p.availability !== false && !p.track_inventory
      );
      if (simple) {
        productId = simple.id;
      }
    }

    if (productId === null) {
      const catCreate = http.post(
        `${BASE_URL}/api/v1/owner/categories`,
        JSON.stringify({
          name: 'K6 Load Menu',
          name_ar: 'قائمة الضغط',
          name_en: 'K6 Load Menu',
          availability: true,
          branch_ids: [branchId],
        }),
        ownerParams
      );
      const categoryId = catCreate.status === 201 ? catCreate.json('id') : null;
      const prodCreate = http.post(
        `${BASE_URL}/api/v1/owner/products`,
        JSON.stringify({
          name: 'K6 Espresso',
          category_id: categoryId,
          price: 45.0,
          use_variants: false,
          availability: true,
          requires_barista: true,
          track_inventory: false,
          branch_ids: [branchId],
        }),
        ownerParams
      );
      if (prodCreate.status !== 201) {
        fail(`Failed creating K6 product (${prodCreate.status}): ${prodCreate.body}`);
      }
      productId = prodCreate.json('id');
    }

    const activeShiftRes = http.get(
      `${BASE_URL}/api/v1/pos/shifts/active?branch_id=${branchId}`,
      cashierParams
    );
    if (activeShiftRes.status === 200 && activeShiftRes.json('active_shift') === null) {
      const openShiftRes = http.post(
        `${BASE_URL}/api/v1/pos/shifts/open`,
        JSON.stringify({ branch_id: branchId, opening_cash: 500.0 }),
        cashierParams
      );
      if (openShiftRes.status !== 201 && openShiftRes.status !== 409) {
        fail(`Failed opening K6 cashier shift (${openShiftRes.status}): ${openShiftRes.body}`);
      }
    }
  }

  return { tokens, branchId, productId };
}

export default function (data) {
  const healthRes = http.get(`${BASE_URL}/api/v1/health`);
  check(healthRes, {
    'health 200': (r) => r.status === 200,
  });

  const bucket = __VU % 20;
  const branchId = data.branchId;

  if (bucket <= 8) {
    // 45% Cashier POS traffic
    const params = authHeaders(data.tokens.cashier, 0, __VU);
    const catRes = http.get(`${BASE_URL}/api/v1/pos/catalog?branch_id=${branchId}`, params);
    posLatency.add(catRes.timings.duration);
    check(catRes, { 'pos catalog 200': (r) => r.status === 200 });

    const ordersRes = http.get(
      `${BASE_URL}/api/v1/pos/orders?branch_id=${branchId}&limit=50`,
      params
    );
    posLatency.add(ordersRes.timings.duration);
    check(ordersRes, { 'pos orders 200': (r) => r.status === 200 });

    const shiftRes = http.get(
      `${BASE_URL}/api/v1/pos/shifts/active?branch_id=${branchId}`,
      params
    );
    posLatency.add(shiftRes.timings.duration);
    check(shiftRes, { 'pos active shift 200': (r) => r.status === 200 });

    if (WRITE_ENABLED && data.productId !== null) {
      if (__ITER % 2 === 0) {
        const payRes = http.post(
          `${BASE_URL}/api/v1/pos/checkout`,
          JSON.stringify({
            branch_id: branchId,
            order_type: 'takeaway',
            payment_method: 'cash',
            customer_name: `k6-vu-${__VU}`,
            items: [{ product_id: data.productId, quantity: 1 }],
          }),
          params
        );
        checkoutLatency.add(payRes.timings.duration);
        check(payRes, { 'pos direct checkout 201': (r) => r.status === 201 });
      } else {
        const ordRes = http.post(
          `${BASE_URL}/api/v1/pos/orders`,
          JSON.stringify({
            branch_id: branchId,
            order_type: 'takeaway',
            customer_name: `k6-two-step-${__VU}`,
            items: [{ product_id: data.productId, quantity: 1 }],
          }),
          params
        );
        checkoutLatency.add(ordRes.timings.duration);
        const created = check(ordRes, { 'pos order create 201': (r) => r.status === 201 });
        if (created) {
          const orderId = ordRes.json('id');
          const payRes = http.post(
            `${BASE_URL}/api/v1/pos/orders/${orderId}/pay`,
            JSON.stringify({
              branch_id: branchId,
              payment_method: 'cash',
              amount_paid: 50.0,
            }),
            params
          );
          checkoutLatency.add(payRes.timings.duration);
          check(payRes, { 'pos order pay 200': (r) => r.status === 200 });
        }
      }
    }
  } else if (bucket <= 12) {
    // 20% Barista KDS traffic
    const params = authHeaders(data.tokens.barista, 0, __VU);
    const queueRes = http.get(`${BASE_URL}/api/v1/kds/queue?branch_id=${branchId}`, params);
    kdsLatency.add(queueRes.timings.duration);
    check(queueRes, { 'kds queue 200': (r) => r.status === 200 });

    const recentRes = http.get(`${BASE_URL}/api/v1/kds/recent?branch_id=${branchId}`, params);
    kdsLatency.add(recentRes.timings.duration);
    check(recentRes, { 'kds recent 200': (r) => r.status === 200 });
  } else if (bucket <= 15) {
    // 15% Waiter Floor traffic
    const params = authHeaders(data.tokens.waiter, 0, __VU);
    const tablesRes = http.get(`${BASE_URL}/api/v1/floor/tables?branch_id=${branchId}`, params);
    floorLatency.add(tablesRes.timings.duration);
    check(tablesRes, { 'floor tables 200': (r) => r.status === 200 });

    const catRes = http.get(`${BASE_URL}/api/v1/pos/catalog?branch_id=${branchId}`, params);
    floorLatency.add(catRes.timings.duration);
    check(catRes, { 'waiter catalog 200': (r) => r.status === 200 });
  } else if (bucket <= 17) {
    // 10% Branch Manager traffic
    const params = authHeaders(data.tokens.manager, 0, __VU);
    const ovRes = http.get(`${BASE_URL}/api/v1/manager/overview?branch_id=${branchId}`, params);
    reportsLatency.add(ovRes.timings.duration);
    check(ovRes, { 'manager overview 200': (r) => r.status === 200 });

    const invRes = http.get(`${BASE_URL}/api/v1/manager/inventory?branch_id=${branchId}`, params);
    reportsLatency.add(invRes.timings.duration);
    check(invRes, { 'manager inventory 200': (r) => r.status === 200 });

    const repRes = http.get(
      `${BASE_URL}/api/v1/manager/reports/financial?branch_id=${branchId}`,
      params
    );
    reportsLatency.add(repRes.timings.duration);
    check(repRes, { 'manager financial report 200': (r) => r.status === 200 });
  } else {
    // 10% Owner + Report Exports traffic
    const params = authHeaders(data.tokens.owner, 0, __VU);
    const ovRes = http.get(`${BASE_URL}/api/v1/owner/overview`, params);
    reportsLatency.add(ovRes.timings.duration);
    check(ovRes, { 'owner overview 200': (r) => r.status === 200 });

    const repRes = http.get(`${BASE_URL}/api/v1/owner/reports/financial`, params);
    reportsLatency.add(repRes.timings.duration);
    check(repRes, { 'owner financial report 200': (r) => r.status === 200 });

    if (__ITER % 5 === 0) {
      const csvRes = http.get(`${BASE_URL}/api/v1/owner/reports/export.csv`, params);
      reportsLatency.add(csvRes.timings.duration);
      check(csvRes, { 'owner csv export 200': (r) => r.status === 200 });

      const xlsxRes = http.get(`${BASE_URL}/api/v1/owner/reports/export.xlsx`, params);
      reportsLatency.add(xlsxRes.timings.duration);
      check(xlsxRes, { 'owner xlsx export 200': (r) => r.status === 200 });
    }
  }

  sleep(0.2);
}
