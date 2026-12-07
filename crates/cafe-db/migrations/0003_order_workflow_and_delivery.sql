-- Split payment tracking from kitchen/barista preparation, delivery driver tracking,
-- product barista requirement flag, and configurable workflow/printing settings.

DO $$
DECLARE
    c_name TEXT;
BEGIN
    SELECT conname INTO c_name
    FROM pg_constraint
    WHERE conrelid = 'orders'::regclass
      AND contype = 'c'
      AND pg_get_constraintdef(oid) LIKE '%pending%'
      AND pg_get_constraintdef(oid) LIKE '%completed%';

    IF c_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE orders DROP CONSTRAINT %I', c_name);
    END IF;
END $$;

ALTER TABLE orders
    DROP CONSTRAINT IF EXISTS orders_status_check;

ALTER TABLE orders
    ADD CONSTRAINT orders_status_check
    CHECK (status IN ('pending', 'preparing', 'ready', 'out_for_delivery', 'delivered', 'completed', 'cancelled'));

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS payment_status VARCHAR(20) NOT NULL DEFAULT 'unpaid';

ALTER TABLE orders
    DROP CONSTRAINT IF EXISTS orders_payment_status_check;

ALTER TABLE orders
    ADD CONSTRAINT orders_payment_status_check
    CHECK (payment_status IN ('unpaid', 'paid'));

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS driver_name VARCHAR(120),
    ADD COLUMN IF NOT EXISTS barista_dismissed_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS requires_barista BOOLEAN NOT NULL DEFAULT TRUE;

UPDATE orders
SET payment_status = 'paid'
WHERE status = 'completed' AND payment_status = 'unpaid';

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS requires_barista BOOLEAN NOT NULL DEFAULT TRUE;

INSERT INTO system_settings (setting_key, setting_value, setting_description)
VALUES
    ('barista_workflow_mode', 'ticket_only', 'طريقة تشغيل البار والمطبخ (ticket_only | screen_only | screen_and_ticket)'),
    ('auto_print_customer_receipt', 'true', 'طباعة فاتورة الزبون تلقائياً عند التحصيل'),
    ('auto_print_kitchen_ticket', 'true', 'طباعة بون المطبخ تلقائياً عند إرسال الطلب'),
    ('barista_enable_keyboard_bump', 'true', 'تفعيل إنهاء طلبات التيك أواي بالكيبورد وقارئ الباركود'),
    ('barista_enable_double_tap_bump', 'true', 'تفعيل الضغط المزدوج على كارت التيك أواي لإنهائه'),
    ('barista_auto_clear_minutes', '30', 'مدة الأمان بالمسح التلقائي لطلبات التيك أواي المدفوعة بالدقائق (0 للتعطيل)')
ON CONFLICT (setting_key) DO NOTHING;
