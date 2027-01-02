-- Migration 0014: Hot-path performance indexes for high-concurrency POS, floor, reports, and audit logs.

CREATE INDEX IF NOT EXISTS idx_orders_branch_created
    ON orders (branch_id, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_orders_table_active
    ON orders (table_id, status)
    WHERE deleted_at IS NULL AND table_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_invoices_branch_status_created
    ON invoices (branch_id, status, created_at DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_activity_log_created_desc
    ON activity_log (created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS idx_reservations_table_active
    ON table_reservations (table_id, status)
    WHERE status IN ('pending', 'confirmed');
