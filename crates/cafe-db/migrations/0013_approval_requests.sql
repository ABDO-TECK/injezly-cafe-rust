-- Stage 36: Real-time Manager/Owner Approval Requests (alongside password auth)
CREATE TABLE IF NOT EXISTS approval_requests (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    requester_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    requester_name VARCHAR(120) NOT NULL,
    requester_role VARCHAR(32) NOT NULL,
    action_type VARCHAR(48) NOT NULL,
    target_order_id BIGINT REFERENCES orders(id) ON DELETE SET NULL,
    target_invoice_id BIGINT REFERENCES invoices(id) ON DELETE SET NULL,
    summary TEXT NOT NULL,
    reason TEXT,
    payload_json TEXT NOT NULL DEFAULT '{}',
    status VARCHAR(24) NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled', 'consumed')),
    reviewer_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    reviewer_name VARCHAR(120),
    reviewer_note TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    decided_at TIMESTAMPTZ,
    consumed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_approval_requests_branch_status
    ON approval_requests (branch_id, status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_approval_requests_requester_status
    ON approval_requests (requester_id, status, created_at DESC);
