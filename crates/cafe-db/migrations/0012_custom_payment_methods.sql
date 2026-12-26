-- Stage 35: Support customizable payment methods on invoices
DO $$
DECLARE
    con_name TEXT;
BEGIN
    FOR con_name IN
        SELECT c.conname
        FROM pg_constraint c
        JOIN pg_class t ON t.oid = c.conrelid
        JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY(c.conkey)
        WHERE t.relname = 'invoices'
          AND c.contype = 'c'
          AND a.attname = 'payment_method'
    LOOP
        EXECUTE format('ALTER TABLE invoices DROP CONSTRAINT %I', con_name);
    END LOOP;
END $$;

ALTER TABLE invoices
    ALTER COLUMN payment_method TYPE VARCHAR(64);

ALTER TABLE invoices
    DROP CONSTRAINT IF EXISTS invoices_payment_method_nonempty_check;

ALTER TABLE invoices
    ADD CONSTRAINT invoices_payment_method_nonempty_check
    CHECK (length(btrim(payment_method)) > 0);
