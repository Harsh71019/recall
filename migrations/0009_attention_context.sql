ALTER TABLE attention_session ADD COLUMN context jsonb CHECK (jsonb_typeof(context) = 'object');
ALTER TABLE battery_assessment ADD COLUMN context jsonb CHECK (jsonb_typeof(context) = 'object');
