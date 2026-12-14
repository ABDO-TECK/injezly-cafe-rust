-- Dedicated Add-ons / Modifiers system (groups, options, category/product links, order item selections & invoice printing)

CREATE TABLE IF NOT EXISTS modifier_groups (
    id BIGSERIAL PRIMARY KEY,
    branch_id BIGINT REFERENCES branches(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    selection_mode VARCHAR(16) NOT NULL DEFAULT 'multiple' CHECK (selection_mode IN ('single', 'multiple')),
    is_required BOOLEAN NOT NULL DEFAULT FALSE,
    max_selections INTEGER CHECK (max_selections IS NULL OR max_selections > 0),
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_modifier_groups_branch
    ON modifier_groups (branch_id, sort_order, id);

CREATE TABLE IF NOT EXISTS modifier_options (
    id BIGSERIAL PRIMARY KEY,
    group_id BIGINT NOT NULL REFERENCES modifier_groups(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    price NUMERIC(10, 2) NOT NULL DEFAULT 0 CHECK (price >= 0),
    material_id BIGINT REFERENCES inventory_materials(id) ON DELETE SET NULL,
    deduct_quantity NUMERIC(12, 3) NOT NULL DEFAULT 0 CHECK (deduct_quantity >= 0),
    deduct_unit VARCHAR(24) NOT NULL DEFAULT 'piece',
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_modifier_options_group
    ON modifier_options (group_id, sort_order, id);

CREATE TABLE IF NOT EXISTS category_modifier_groups (
    category_id BIGINT NOT NULL REFERENCES product_categories(id) ON DELETE CASCADE,
    modifier_group_id BIGINT NOT NULL REFERENCES modifier_groups(id) ON DELETE CASCADE,
    PRIMARY KEY (category_id, modifier_group_id)
);

CREATE INDEX IF NOT EXISTS idx_cat_mod_groups_group
    ON category_modifier_groups (modifier_group_id);

CREATE TABLE IF NOT EXISTS product_modifier_groups (
    product_id BIGINT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    modifier_group_id BIGINT NOT NULL REFERENCES modifier_groups(id) ON DELETE CASCADE,
    PRIMARY KEY (product_id, modifier_group_id)
);

CREATE INDEX IF NOT EXISTS idx_prod_mod_groups_group
    ON product_modifier_groups (modifier_group_id);

CREATE TABLE IF NOT EXISTS order_item_modifiers (
    id BIGSERIAL PRIMARY KEY,
    order_item_id BIGINT NOT NULL REFERENCES order_items(id) ON DELETE CASCADE,
    modifier_option_id BIGINT REFERENCES modifier_options(id) ON DELETE SET NULL,
    group_name VARCHAR(120) NOT NULL DEFAULT '',
    modifier_name VARCHAR(120) NOT NULL,
    price NUMERIC(10, 2) NOT NULL DEFAULT 0,
    material_id BIGINT REFERENCES inventory_materials(id) ON DELETE SET NULL,
    deduct_quantity NUMERIC(12, 3) NOT NULL DEFAULT 0,
    deduct_unit VARCHAR(24) NOT NULL DEFAULT 'piece',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_order_item_modifiers_item
    ON order_item_modifiers (order_item_id, id);

ALTER TABLE invoice_items
    ADD COLUMN IF NOT EXISTS modifiers_text TEXT;
