-- Stage 17: Allow exact driver-reported paper widths (e.g. 57mm, 58mm, 72mm, 76mm, 80mm, 210mm, 216mm)

ALTER TABLE printers
    DROP CONSTRAINT IF EXISTS printers_paper_width_mm_check;

ALTER TABLE printers
    ADD CONSTRAINT printers_paper_width_mm_check
        CHECK (paper_width_mm BETWEEN 40 AND 250);

ALTER TABLE printers
    DROP CONSTRAINT IF EXISTS printers_printable_width_mm_check;

ALTER TABLE printers
    ADD CONSTRAINT printers_printable_width_mm_check
        CHECK (printable_width_mm BETWEEN 35 AND 250);
