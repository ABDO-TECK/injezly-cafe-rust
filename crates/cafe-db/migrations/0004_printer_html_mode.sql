-- Stage 14: Embedded Silent HTML Print Mode (QZ Tray replacement) on Printers

ALTER TABLE printers
    ADD COLUMN IF NOT EXISTS print_mode VARCHAR(20) NOT NULL DEFAULT 'html_silent'
    CHECK (print_mode IN ('html_silent', 'escpos_raw'));

UPDATE printers
SET print_mode = CASE
    WHEN connection_type IN ('network_tcp', 'raw_device') THEN 'escpos_raw'
    ELSE 'html_silent'
END;
