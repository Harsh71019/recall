-- Tokens for an external agent (a scheduled Claude task) that drafts and grades
-- study questions through the API instead of the Ollama worker.
ALTER TABLE integration_token DROP CONSTRAINT integration_token_scope_check;
ALTER TABLE integration_token ADD CHECK (scope IN ('apple-health:write','hud:read','study:agent'));
