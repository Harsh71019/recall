-- Optional 2-back working-memory task, analysed on its own axis (PLAN §3.1).
ALTER TABLE battery_assessment
    DROP CONSTRAINT battery_assessment_protocol_check,
    ADD CONSTRAINT battery_assessment_protocol_check CHECK (protocol IN ('sart-v1', 'digit-span-v1', 'n-back-v1'));
