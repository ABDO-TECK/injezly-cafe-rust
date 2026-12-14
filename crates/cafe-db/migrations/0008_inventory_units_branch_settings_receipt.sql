-- Stage 21: Comprehensive Inventory (Units, Raw Materials, Recipes, Branch Transfers),
-- Branch-Scoped Settings, Shift Sales Guard & Counter Reset, and Receipt Paid/Change fields.

-- 1. Upgrade inventory table: allow decimal quantities and remove non-negative CHECK so allow_negative_stock can work
DO $$
DECLARE
    c_name TEXT;
BEGIN
    FOR c_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'inventory'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) LIKE '%quantity%'
    LOOP
        EXECUTE format('ALTER TABLE inventory DROP CONSTRAINT IF EXISTS %I', c_name);
    END LOOP;
END $$;

ALTER TABLE inventory
    ALTER COLUMN quantity TYPE NUMERIC(14, 3) USING quantity::NUMERIC(14, 3);
ALTER TABLE inventory
    ALTER COLUMN quantity SET DEFAULT 0;
ALTER TABLE inventory
    ADD COLUMN IF NOT EXISTS unit VARCHAR(20) NOT NULL DEFAULT 'piece';
ALTER TABLE inventory
    ADD COLUMN IF NOT EXISTS min_stock_level NUMERIC(14, 3) NOT NULL DEFAULT 5;
ALTER TABLE inventory
    ADD COLUMN IF NOT EXISTS cost_per_unit NUMERIC(12, 4);

-- 2. Upgrade inventory_history table: decimal amounts, unit column, expanded change types
DO $$
DECLARE
    c_name TEXT;
BEGIN
    FOR c_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'inventory_history'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) LIKE '%type%'
    LOOP
        EXECUTE format('ALTER TABLE inventory_history DROP CONSTRAINT IF EXISTS %I', c_name);
    END LOOP;
END $$;

ALTER TABLE inventory_history
    ALTER COLUMN change_amount TYPE NUMERIC(14, 3) USING change_amount::NUMERIC(14, 3);
ALTER TABLE inventory_history
    ALTER COLUMN old_quantity TYPE NUMERIC(14, 3) USING old_quantity::NUMERIC(14, 3);
ALTER TABLE inventory_history
    ALTER COLUMN new_quantity TYPE NUMERIC(14, 3) USING new_quantity::NUMERIC(14, 3);
ALTER TABLE inventory_history
    ADD COLUMN IF NOT EXISTS unit VARCHAR(20) NOT NULL DEFAULT 'piece';

ALTER TABLE inventory_history
    DROP CONSTRAINT IF EXISTS inventory_history_type_check;
ALTER TABLE inventory_history
    ADD CONSTRAINT inventory_history_type_check
    CHECK (type IN ('add', 'remove', 'order', 'waste', 'audit', 'transfer_in', 'transfer_out'));

-- 3. Upgrade products & product_variants with measurement units and deduction rules
ALTER TABLE products
    ADD COLUMN IF NOT EXISTS stock_unit VARCHAR(20) NOT NULL DEFAULT 'piece';
ALTER TABLE products
    ADD COLUMN IF NOT EXISTS track_inventory BOOLEAN NOT NULL DEFAULT TRUE;
ALTER TABLE products
    ADD COLUMN IF NOT EXISTS sell_by_weight BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE products
    ADD COLUMN IF NOT EXISTS shared_product_stock BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE product_variants
    ADD COLUMN IF NOT EXISTS stock_deduction_qty NUMERIC(14, 3) NOT NULL DEFAULT 1;
ALTER TABLE product_variants
    ADD COLUMN IF NOT EXISTS stock_deduction_unit VARCHAR(20) NOT NULL DEFAULT 'piece';

-- 4. Upgrade order_items & invoice_items to support decimal quantities (e.g., 0.250 kg, 1.5 L)
DO $$
DECLARE
    c_name TEXT;
BEGIN
    FOR c_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'order_items'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) LIKE '%quantity%'
    LOOP
        EXECUTE format('ALTER TABLE order_items DROP CONSTRAINT IF EXISTS %I', c_name);
    END LOOP;

    FOR c_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'invoice_items'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) LIKE '%quantity%'
    LOOP
        EXECUTE format('ALTER TABLE invoice_items DROP CONSTRAINT IF EXISTS %I', c_name);
    END LOOP;
END $$;

ALTER TABLE order_items
    ALTER COLUMN quantity TYPE NUMERIC(14, 3) USING quantity::NUMERIC(14, 3);
ALTER TABLE order_items
    DROP CONSTRAINT IF EXISTS order_items_quantity_check;
ALTER TABLE order_items
    ADD CONSTRAINT order_items_quantity_check CHECK (quantity > 0);

ALTER TABLE invoice_items
    ALTER COLUMN quantity TYPE NUMERIC(14, 3) USING quantity::NUMERIC(14, 3);
ALTER TABLE invoice_items
    DROP CONSTRAINT IF EXISTS invoice_items_quantity_check;
ALTER TABLE invoice_items
    ADD CONSTRAINT invoice_items_quantity_check CHECK (quantity > 0);

-- 5. Add amount_paid & change_amount to invoices
ALTER TABLE invoices
    ADD COLUMN IF NOT EXISTS amount_paid NUMERIC(10, 2);
ALTER TABLE invoices
    ADD COLUMN IF NOT EXISTS change_amount NUMERIC(10, 2);

-- 6. Raw Materials, Branch Material Stock, Material History, and Variant Recipes
CREATE TABLE IF NOT EXISTS inventory_materials (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(120) NOT NULL,
    sku VARCHAR(60),
    category VARCHAR(80),
    unit VARCHAR(20) NOT NULL DEFAULT 'g',
    cost_per_unit NUMERIC(12, 4) NOT NULL DEFAULT 0,
    min_stock_level NUMERIC(14, 3) NOT NULL DEFAULT 0,
    branch_id BIGINT REFERENCES branches(id) ON DELETE CASCADE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_inventory_materials_branch ON inventory_materials (branch_id);

CREATE TABLE IF NOT EXISTS branch_material_stock (
    id BIGSERIAL PRIMARY KEY,
    material_id BIGINT NOT NULL REFERENCES inventory_materials(id) ON DELETE CASCADE,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    quantity NUMERIC(14, 3) NOT NULL DEFAULT 0,
    min_stock_level NUMERIC(14, 3),
    last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (branch_id, material_id)
);

CREATE TABLE IF NOT EXISTS material_stock_history (
    id BIGSERIAL PRIMARY KEY,
    material_id BIGINT NOT NULL REFERENCES inventory_materials(id) ON DELETE CASCADE,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE RESTRICT,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    change_amount NUMERIC(14, 3) NOT NULL,
    old_quantity NUMERIC(14, 3) NOT NULL,
    new_quantity NUMERIC(14, 3) NOT NULL,
    unit VARCHAR(20) NOT NULL,
    type VARCHAR(20) NOT NULL CHECK (type IN ('add', 'remove', 'order', 'waste', 'audit', 'transfer_in', 'transfer_out')),
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_mat_hist_branch_created
    ON material_stock_history (branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS variant_stock_recipes (
    id BIGSERIAL PRIMARY KEY,
    product_variant_id BIGINT NOT NULL REFERENCES product_variants(id) ON DELETE CASCADE,
    material_id BIGINT NOT NULL REFERENCES inventory_materials(id) ON DELETE CASCADE,
    quantity_required NUMERIC(14, 3) NOT NULL CHECK (quantity_required > 0),
    unit VARCHAR(20) NOT NULL DEFAULT 'g',
    UNIQUE (product_variant_id, material_id)
);

-- 7. Branch-Scoped Settings table & 4 new system_settings defaults
CREATE TABLE IF NOT EXISTS branch_settings (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    setting_key VARCHAR(100) NOT NULL,
    setting_value TEXT,
    updated_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (branch_id, setting_key)
);

CREATE INDEX IF NOT EXISTS idx_branch_settings_branch_id ON branch_settings (branch_id);

INSERT INTO system_settings (setting_key, setting_value, setting_description)
VALUES
    ('inventory_enabled', 'true', 'تفعيل نظام المخزون والخصم التلقائي'),
    ('allow_negative_stock', 'false', 'السماح بالبيع بالسالب عند نفاد المخزون'),
    ('require_open_shift_for_sales', 'true', 'منع الكاشير من البيع بدون وردية مفتوحة'),
    ('reset_order_counter_on_shift', 'true', 'إعادة ترقيم الطلبات من 1 عند فتح كل وردية جديدة')
ON CONFLICT (setting_key) DO NOTHING;
