-- Stage 16: Smart Driver Auto-Profiling & Per-Printer Layout Calibration Settings

ALTER TABLE printers
    DROP CONSTRAINT IF EXISTS printers_paper_width_mm_check;

ALTER TABLE printers
    ADD CONSTRAINT printers_paper_width_mm_check
        CHECK (paper_width_mm IN (58, 80, 210));

ALTER TABLE printers
    ADD COLUMN IF NOT EXISTS driver_name VARCHAR(255) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS printer_kind VARCHAR(32) NOT NULL DEFAULT 'thermal_80'
        CHECK (printer_kind IN ('thermal_80', 'thermal_58', 'a4_office', 'pdf_virtual')),
    ADD COLUMN IF NOT EXISTS auto_layout BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS printable_width_mm INTEGER NOT NULL DEFAULT 72
        CHECK (printable_width_mm BETWEEN 40 AND 210),
    ADD COLUMN IF NOT EXISTS font_size_px INTEGER NOT NULL DEFAULT 11
        CHECK (font_size_px BETWEEN 7 AND 20),
    ADD COLUMN IF NOT EXISTS font_weight INTEGER NOT NULL DEFAULT 600
        CHECK (font_weight IN (400, 500, 600, 700, 800, 900)),
    ADD COLUMN IF NOT EXISTS border_width_pt DOUBLE PRECISION NOT NULL DEFAULT 1.0
        CHECK (border_width_pt >= 0.25 AND border_width_pt <= 3.0),
    ADD COLUMN IF NOT EXISTS margin_mm INTEGER NOT NULL DEFAULT 1
        CHECK (margin_mm BETWEEN 0 AND 15),
    ADD COLUMN IF NOT EXISTS print_scale INTEGER NOT NULL DEFAULT 95
        CHECK (print_scale BETWEEN 50 AND 150),
    ADD COLUMN IF NOT EXISTS line_height_pct INTEGER NOT NULL DEFAULT 125
        CHECK (line_height_pct BETWEEN 100 AND 180);

UPDATE printers
SET
    printer_kind = CASE WHEN paper_width_mm = 58 THEN 'thermal_58' ELSE 'thermal_80' END,
    printable_width_mm = CASE WHEN paper_width_mm = 58 THEN 48 ELSE 72 END,
    font_size_px = CASE WHEN paper_width_mm = 58 THEN 10 ELSE 11 END,
    border_width_pt = CASE WHEN paper_width_mm = 58 THEN 0.75 ELSE 1.0 END
WHERE driver_name = '' AND printable_width_mm = 72 AND paper_width_mm = 58;
