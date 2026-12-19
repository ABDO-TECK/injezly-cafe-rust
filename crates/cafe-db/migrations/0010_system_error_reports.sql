CREATE TABLE IF NOT EXISTS system_error_reports (
    id BIGSERIAL PRIMARY KEY,
    error_code VARCHAR(80) NOT NULL DEFAULT 'runtime_error',
    severity VARCHAR(16) NOT NULL DEFAULT 'error'
        CHECK (severity IN ('warning', 'error', 'critical')),
    source VARCHAR(24) NOT NULL DEFAULT 'backend'
        CHECK (source IN ('backend', 'frontend', 'database', 'backup', 'printer', 'network', 'user_report')),
    module VARCHAR(80) NOT NULL DEFAULT 'general',
    title VARCHAR(255) NOT NULL,
    message TEXT NOT NULL,
    technical_details TEXT,
    http_method VARCHAR(12),
    endpoint VARCHAR(255),
    http_status INTEGER,
    branch_id BIGINT REFERENCES branches(id) ON DELETE SET NULL,
    user_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    user_name VARCHAR(120),
    user_role VARCHAR(32),
    app_version VARCHAR(40) NOT NULL DEFAULT '',
    client_info VARCHAR(255),
    is_resolved BOOLEAN NOT NULL DEFAULT FALSE,
    resolved_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_sys_err_created
    ON system_error_reports (created_at DESC);

CREATE INDEX IF NOT EXISTS idx_sys_err_branch_resolved
    ON system_error_reports (branch_id, is_resolved, created_at DESC);
