-- What the accounts of an organization begin with. The number is of the
-- last entry; the first month is that of every year.
alter table organizations
    add column prefix      text not null default 'FAU' check (prefix ~ '^[A-Z0-9]{1,8}$'),
    add column begins      date not null default '2026-08-01'
                           check (extract(day from begins) = 1),
    add column last_number integer not null default 0;

-- Where money is. Amounts are whole øre, here and everywhere.
create table accounts (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    kind            text not null check (kind in ('bank', 'savings', 'vipps', 'cash')),
    name            text not null,
    -- What was there as the accounts begin.
    opening         bigint not null check (opening >= 0),
    -- No longer offered for new entries.
    closed          boolean not null default false,
    unique (organization_id, id)
);
create unique index accounts_name on accounts (organization_id, lower(name));

create table categories (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    kind            text not null check (kind in ('income', 'expense')),
    name            text not null,
    closed          boolean not null default false,
    unique (organization_id, id)
);
create unique index categories_name on categories (organization_id, kind, lower(name));

create table events (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    name            text not null,
    day             date not null,
    unique (organization_id, id)
);

-- What has happened, which is never changed: a mistake is reversed by an
-- entry of its own, and recorded anew by another. Those have what they are
-- about in `reverses` and `corrects`.
create table entries (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    number          integer not null,
    kind            text not null check (kind in ('income', 'expense', 'reversal')),
    day             date not null,
    description     text not null,
    -- Who was paid, or who paid.
    party           text,
    -- Why an expense has no receipt.
    no_receipt      text,
    -- Why it was reversed, unless what corrects it says so.
    reason          text,
    reverses        uuid unique,
    corrects        uuid unique,
    created_by      uuid not null references users,
    created_at      timestamptz not null default now(),
    unique (organization_id, number),
    unique (organization_id, id),
    foreign key (organization_id, reverses) references entries (organization_id, id),
    foreign key (organization_id, corrects) references entries (organization_id, id),
    check ((kind = 'reversal') = (reverses is not null))
);
create index entries_day on entries (organization_id, day);

-- Double entry: what comes to an account is positive, and so is what an
-- expense is of. Those of an entry add up to nothing.
create table postings (
    entry_id        uuid not null,
    line            smallint not null,
    organization_id uuid not null,
    account_id      uuid,
    category_id     uuid,
    event_id        uuid,
    amount          bigint not null check (amount <> 0),
    primary key (entry_id, line),
    foreign key (organization_id, entry_id) references entries (organization_id, id),
    foreign key (organization_id, account_id) references accounts (organization_id, id),
    foreign key (organization_id, category_id) references categories (organization_id, id),
    foreign key (organization_id, event_id) references events (organization_id, id),
    check (num_nonnulls(account_id, category_id) = 1),
    check (event_id is null or category_id is not null)
);
create index postings_account on postings (account_id);
create index postings_category on postings (category_id);
create index postings_event on postings (event_id);

-- Uploaded before the entry it is for. One that is of none is deleted after
-- a day. What corrects an entry can have the same receipts.
create table receipts (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    name            text not null,
    media_type      text not null,
    content         bytea not null,
    size            integer not null generated always as (octet_length(content)) stored,
    uploaded_by     uuid not null references users,
    uploaded_at     timestamptz not null default now(),
    unique (organization_id, id)
);
-- They are compressed as they are.
alter table receipts alter column content set storage external;

create table entry_receipts (
    entry_id        uuid not null,
    receipt_id      uuid not null,
    organization_id uuid not null,
    position        smallint not null,
    primary key (entry_id, receipt_id),
    unique (entry_id, position),
    foreign key (organization_id, entry_id) references entries (organization_id, id),
    foreign key (organization_id, receipt_id) references receipts (organization_id, id)
);
create index entry_receipts_receipt on entry_receipts (receipt_id);

create trigger entries_stay before update or delete or truncate on entries
    for each statement execute function refuse_change();
create trigger postings_stay before update or delete or truncate on postings
    for each statement execute function refuse_change();
create trigger entry_receipts_stay before update or delete or truncate on entry_receipts
    for each statement execute function refuse_change();
create trigger receipts_stay before update on receipts
    for each statement execute function refuse_change();

-- Checked as the transaction ends, once all of it is there.
create function check_balance() returns trigger language plpgsql as $$
begin
    if (select coalesce(sum(amount), 1) from postings where entry_id = new.id) <> 0 then
        raise exception 'entry % does not balance', new.number;
    end if;
    return null;
end $$;
create constraint trigger entries_balance after insert on entries
    deferrable initially deferred for each row execute function check_balance();

-- Nothing is added to an entry after the transaction it was made in.
create function check_entry_is_new() returns trigger language plpgsql as $$
begin
    if (select created_at from entries where id = new.entry_id) <> now() then
        raise exception 'postings are made with their entry';
    end if;
    return new;
end $$;
create trigger postings_are_whole before insert on postings
    for each row execute function check_entry_is_new();
