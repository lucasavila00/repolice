-- The places that can break a rule. The tasks are jobs of the crate `job-queue`, which has its own tables.
CREATE TABLE places (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  repository TEXT NOT NULL,
  rule TEXT NOT NULL,
  package TEXT NOT NULL,
  -- The hash of the package when the place was found.
  package_hash TEXT NOT NULL,
  -- From the folder of the package.
  file TEXT NOT NULL,
  code TEXT NOT NULL,
  -- The sentence of the rule.
  sentence TEXT NOT NULL,
  fact TEXT NOT NULL,
  found_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX places_of ON places (repository, rule, package);

-- How a place ended. A place with no row is open.
CREATE TABLE outcomes (
  place BIGINT PRIMARY KEY REFERENCES places (id),
  kind TEXT NOT NULL CHECK (kind IN ('pull_request', 'issue', 'wrong')),
  -- The link, or why the place is wrong.
  value TEXT NOT NULL,
  ended_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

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
