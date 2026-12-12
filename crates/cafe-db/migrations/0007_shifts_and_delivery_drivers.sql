-- Stage 18: Cashier Shifts lifecycle, Delivery Drivers directory, and shift_report print job type.

CREATE TABLE IF NOT EXISTS cashier_shifts (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE RESTRICT,
    cashier_id BIGINT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    status VARCHAR(20) NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    opening_cash NUMERIC(10, 2) NOT NULL DEFAULT 0.00 CHECK (opening_cash >= 0),
    closing_cash NUMERIC(10, 2) CHECK (closing_cash IS NULL OR closing_cash >= 0),
    expected_cash NUMERIC(10, 2) NOT NULL DEFAULT 0.00,
    cash_variance NUMERIC(10, 2) NOT NULL DEFAULT 0.00,
    opening_notes TEXT,
    closing_notes TEXT,
    opened_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    closed_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_cashier_shifts_open_user
    ON cashier_shifts (branch_id, cashier_id)
    WHERE status = 'open';

CREATE INDEX IF NOT EXISTS idx_cashier_shifts_branch_opened
    ON cashier_shifts (branch_id, opened_at DESC);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS shift_id BIGINT REFERENCES cashier_shifts(id) ON DELETE SET NULL;

ALTER TABLE invoices
    ADD COLUMN IF NOT EXISTS shift_id BIGINT REFERENCES cashier_shifts(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_orders_shift_id
    ON orders (shift_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_invoices_shift_id
    ON invoices (shift_id)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS delivery_drivers (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    phone VARCHAR(30),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (branch_id, name)
);

CREATE INDEX IF NOT EXISTS idx_delivery_drivers_branch_active
    ON delivery_drivers (branch_id, is_active);

DO $$
DECLARE
    c_name TEXT;
BEGIN
    SELECT conname INTO c_name
    FROM pg_constraint
    WHERE conrelid = 'print_jobs'::regclass
      AND contype = 'c'
      AND pg_get_constraintdef(oid) LIKE '%job_type%';

    IF c_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE print_jobs DROP CONSTRAINT %I', c_name);
    END IF;
END $$;

ALTER TABLE print_jobs
    DROP CONSTRAINT IF EXISTS print_jobs_job_type_check;

ALTER TABLE print_jobs
    ADD CONSTRAINT print_jobs_job_type_check
    CHECK (job_type IN ('receipt', 'kitchen_ticket', 'test_slip', 'drawer_kick', 'shift_report'));
