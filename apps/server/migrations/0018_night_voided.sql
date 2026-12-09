ALTER TABLE nights DROP CONSTRAINT nights_status_check;
ALTER TABLE nights ADD CONSTRAINT nights_status_check
    CHECK (status IN ('running', 'finished', 'expired', 'voided'));
