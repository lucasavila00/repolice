-- The queue: one rule against one package.
CREATE TABLE tasks (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  -- <owner>/<name> on GitHub.
  repository TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('suspect', 'review')),
  rule TEXT NOT NULL,
  package TEXT NOT NULL,
  -- The hashes of git. With them, the same check never runs two times.
  rule_hash TEXT NOT NULL,
  package_hash TEXT NOT NULL,
  -- The commit that the AI reads.
  commit TEXT NOT NULL,
  -- The places that a review checks. NULL for a suspect task.
  places JSONB,
  added_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  -- A new one at each take: an AI that lost its task cannot answer for the next one.
  ticket TEXT UNIQUE,
  taken_at TIMESTAMPTZ,
  -- The email of the person of the AI.
  taken_by TEXT,
  done_at TIMESTAMPTZ,
  answer JSONB,
  UNIQUE (repository, kind, rule, package, rule_hash, package_hash),
  CHECK ((kind = 'review') = (places IS NOT NULL)),
  CHECK ((done_at IS NULL) = (answer IS NULL))
);
CREATE INDEX tasks_open ON tasks (repository, id) WHERE done_at IS NULL;

-- Who a person is at the issuer.
CREATE TABLE people (
  issuer TEXT NOT NULL,
  subject TEXT NOT NULL,
  -- In lower case. Each yes of the issuer writes the one that it gives.
  email TEXT NOT NULL,
  PRIMARY KEY (issuer, subject)
);

-- The browsers and the MCP clients that are signed in.
CREATE TABLE sign_ins (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  issuer TEXT NOT NULL,
  subject TEXT NOT NULL,
  -- The refresh token of the issuer, encrypted with a key of TOKEN_SIGNING_SECRET. The `subject` is its associated data: it
  -- cannot be read in the row of another person.
  upstream BYTEA NOT NULL,
  -- The last time that the issuer said yes.
  confirmed_at TIMESTAMPTZ NOT NULL,
  -- The last time that the issuer said no yes and no no, and whether it was down then: the requests of the next seconds do
  -- not ask it again.
  unknown_at TIMESTAMPTZ,
  unknown_down BOOLEAN,
  -- The SHA-256 of the cookie. NULL for an MCP client.
  cookie TEXT UNIQUE,
  FOREIGN KEY (issuer, subject) REFERENCES people (issuer, subject),
  CHECK ((unknown_at IS NULL) = (unknown_down IS NULL))
);
CREATE INDEX sign_ins_confirmed_at ON sign_ins (confirmed_at);

-- The consents that gave a complete sign-in: each one gives only one.
CREATE TABLE oauth_consents (
  -- The SHA-256 of the handle of the consent page.
  id TEXT PRIMARY KEY,
  expires_at TIMESTAMPTZ NOT NULL
);

-- What a person allowed to an MCP client. Its id is the id of its sign-in.
CREATE TABLE oauth_grants (
  id BIGINT PRIMARY KEY REFERENCES sign_ins (id) ON DELETE CASCADE,
  client TEXT NOT NULL,
  redirect_uri TEXT NOT NULL,
  scope TEXT NOT NULL,
  code_challenge TEXT NOT NULL,
  code TEXT NOT NULL UNIQUE,
  code_used BOOLEAN NOT NULL DEFAULT FALSE,
  code_ends TIMESTAMPTZ NOT NULL
);

-- The refresh tokens of the grants, also the old ones: an old one that comes back ends its sign-in.
CREATE TABLE oauth_refresh_tokens (
  id TEXT PRIMARY KEY,
  "grant" BIGINT NOT NULL REFERENCES oauth_grants (id) ON DELETE CASCADE,
  -- NULL for the newest one. The one before it works until this time, and an older one has -infinity.
  accepted_until TIMESTAMPTZ
);
CREATE INDEX oauth_refresh_tokens_grant ON oauth_refresh_tokens ("grant");

-- The access tokens of the grants.
CREATE TABLE oauth_tokens (
  id TEXT PRIMARY KEY,
  "grant" BIGINT NOT NULL REFERENCES oauth_grants (id) ON DELETE CASCADE,
  expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX oauth_tokens_grant ON oauth_tokens ("grant");
