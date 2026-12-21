-- People are known by their provider's issuer and subject, and are kept from
-- the first time they are let in: by an invitation, or by an email that the
-- configuration names. What they may do is in members.
create table users (
    id             uuid primary key default gen_random_uuid(),
    issuer         text not null,
    subject        text not null,
    provider       text not null check (provider in ('oidc', 'google', 'microsoft', 'github')),
    name           text not null,
    email          text,
    -- Whether the provider vouched for the email at the last sign-in.
    email_verified boolean not null,
    language       text not null check (language in ('nb', 'en')),
    -- The configured email that lets them make organizations, as of the last
    -- sign-in. Taken away as the server starts without it.
    operator_email text,
    last_login_at  timestamptz not null default now(),
    unique (issuer, subject)
);

-- Only hashes of the cookies' tokens are stored. A session tells who someone
-- is; what they may do is asked each time.
create table sessions (
    token_hash bytea primary key,
    user_id    uuid not null references users on delete cascade,
    expires_at timestamptz not null
);
create index sessions_expires_at on sessions (expires_at);
create index sessions_user on sessions (user_id);

-- Sign-ins that have come back from the provider, each good for one session
-- (the sign-in crate).
create table login_callbacks (
    state_hash bytea primary key,
    expires_at timestamptz not null
);
create index login_callbacks_expires_at on login_callbacks (expires_at);

-- Whose accounts they are. All that is of one refers to it, and what refers
-- to something else of it does so by both, so that nothing refers across.
create table organizations (
    id         uuid primary key default gen_random_uuid(),
    name       text not null,
    created_at timestamptz not null default now()
);

-- Who has access to an organization. Everyone who has can see everything.
create table members (
    organization_id uuid not null references organizations,
    user_id         uuid not null references users,
    treasurer       boolean not null,
    administrator   boolean not null,
    joined_at       timestamptz not null default now(),
    primary key (organization_id, user_id)
);
create index members_user on members (user_id);

-- Links by which one person each gets access. Only hashes of their tokens are
-- stored, so a link is told once, as it is made. It is spent as used_at is set.
create table invitations (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    token_hash      bytea not null unique,
    -- Who it is for, as the one who made it wrote.
    name            text not null,
    treasurer       boolean not null,
    administrator   boolean not null,
    created_by      uuid not null references users,
    created_at      timestamptz not null default now(),
    expires_at      timestamptz not null,
    used_by         uuid references users,
    used_at         timestamptz,
    check ((used_by is null) = (used_at is null))
);
create index invitations_organization on invitations (organization_id, created_at);

-- What was done, by whom, for the auditor. Never changed or deleted.
create table changes (
    id              bigint generated always as identity primary key,
    organization_id uuid not null references organizations,
    at              timestamptz not null default now(),
    user_id         uuid not null references users,
    kind            text not null,
    detail          jsonb not null
);
create index changes_organization on changes (organization_id, id);

create function refuse_change() returns trigger language plpgsql as $$
begin
    raise exception '% is only added to', tg_table_name;
end $$;
create trigger changes_stay before update or delete or truncate on changes
    for each statement execute function refuse_change();
