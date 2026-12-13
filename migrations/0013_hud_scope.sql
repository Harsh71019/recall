ALTER TABLE integration_token DROP CONSTRAINT integration_token_scope_check;
ALTER TABLE integration_token ADD CHECK (scope IN ('apple-health:write','hud:read'));
