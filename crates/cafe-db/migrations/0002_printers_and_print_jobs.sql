-- Stage 7: Thermal Printers & ESC/POS Print Job Audit Tables

CREATE TABLE IF NOT EXISTS printers (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    name VARCHAR(100) NOT NULL,
    role VARCHAR(20) NOT NULL CHECK (role IN ('receipt', 'kitchen', 'bar', 'both')),
    connection_type VARCHAR(30) NOT NULL CHECK (connection_type IN ('network_tcp', 'windows_spooler', 'raw_device', 'preview_only')),
    target VARCHAR(255) NOT NULL DEFAULT '',
    paper_width_mm INTEGER NOT NULL DEFAULT 80 CHECK (paper_width_mm IN (58, 80)),
    copies INTEGER NOT NULL DEFAULT 1 CHECK (copies BETWEEN 1 AND 5),
    auto_cut BOOLEAN NOT NULL DEFAULT TRUE,
    open_cash_drawer BOOLEAN NOT NULL DEFAULT FALSE,
    auto_print BOOLEAN NOT NULL DEFAULT FALSE,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    codepage INTEGER NOT NULL DEFAULT 0 CHECK (codepage BETWEEN 0 AND 255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (branch_id, name)
);

CREATE INDEX IF NOT EXISTS idx_printers_branch_role
    ON printers (branch_id, role, is_active);

CREATE TABLE IF NOT EXISTS print_jobs (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    printer_id BIGINT REFERENCES printers(id) ON DELETE SET NULL,
    printer_name VARCHAR(100) NOT NULL,
    job_type VARCHAR(30) NOT NULL CHECK (job_type IN ('receipt', 'kitchen_ticket', 'test_slip', 'drawer_kick')),
    reference_id BIGINT,
    status VARCHAR(20) NOT NULL CHECK (status IN ('sent', 'previewed', 'failed')),
    bytes_count INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_print_jobs_branch_created
    ON print_jobs (branch_id, created_at DESC);
