-- The log of the calls that can change something, for the page `/activity`. Only this page reads it.
CREATE TABLE calls (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  called_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  -- The name of the MCP tool, or `upload` for the checks that `repolice push` sends.
  tool TEXT NOT NULL,
  -- `Ending` of activity.rs.
  ending TEXT NOT NULL,
  -- NULL is not known.
  repository TEXT,
  model TEXT,
  person TEXT,
  -- The number of the job. It can be gone: `release` deletes a look.
  job BIGINT,
  -- The fields that the log keeps. They never have a ticket or a URL of `push`.
  input JSONB NOT NULL,
  said TEXT NOT NULL
);
