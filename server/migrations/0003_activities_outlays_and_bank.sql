-- An activity can go on for years, and so has no day unless it is of one.
alter table events rename to activities;
alter table activities alter column day drop not null;
alter table activities add column closed boolean not null default false;
alter table postings rename column event_id to activity_id;
alter index postings_event rename to postings_activity;

-- What is owed to those who have paid for something: one of each
-- organization, where money never is.
alter table accounts drop constraint accounts_kind_check;
alter table accounts add constraint accounts_kind_check
    check (kind in ('bank', 'savings', 'vipps', 'cash', 'owed'));
create unique index accounts_owed on accounts (organization_id) where kind = 'owed';

-- As in the Norwegian standard chart. No two of an organization are the
-- same: those of accounts and categories are never in each other's range.
alter table accounts add column number smallint;
alter table categories add column number smallint;
update accounts a set number = n.number
from (select id, case kind when 'bank' then 1920 when 'savings' then 1930
                           when 'vipps' then 1970 else 1900 end
                 + row_number() over (partition by organization_id, kind order by name, id) - 1
             as number
      from accounts) n
where n.id = a.id;
update categories c set number = n.number
from (select id, case kind when 'income' then 3000 else 4000 end
                 + 10 * row_number() over (partition by organization_id, kind order by name, id)
             as number
      from categories) n
where n.id = c.id;
-- One that has its name already keeps it.
insert into accounts (organization_id, kind, name, opening, number)
select o.id, 'owed',
       case when exists (select from accounts a
                         where a.organization_id = o.id and lower(a.name) = 'skyldige utlegg')
            then 'Skyldige utlegg (gjeld)' else 'Skyldige utlegg' end,
       0, 2910
from organizations o;
alter table accounts
    alter column number set not null,
    add constraint accounts_number_check
        check (case kind when 'owed' then number between 2000 and 2999
                         else number between 1000 and 1999 end),
    add constraint accounts_owed_check check (kind <> 'owed' or (opening = 0 and not closed));
alter table categories
    alter column number set not null,
    add constraint categories_number_check
        check (case kind when 'income' then number between 3000 and 3999
                         else number between 4000 and 8999 end);
create unique index accounts_number on accounts (organization_id, number);
create unique index categories_number on categories (organization_id, number);

-- An outlay is what someone paid themselves, and `pay_from` where it is to be
-- paid back from.
alter table entries drop constraint entries_kind_check;
alter table entries
    add constraint entries_kind_check check (
        kind in ('income', 'expense', 'outlay', 'payment', 'transfer', 'reversal')),
    add column pay_from uuid,
    add foreign key (organization_id, pay_from) references accounts (organization_id, id),
    add check (kind <> 'outlay' or (party is not null and pay_from is not null));

-- Which payment each outlay is paid by, as of now: gone if the payment is
-- reversed, and of the new one if the outlay is corrected.
create table settlements (
    outlay_id       uuid primary key,
    payment_id      uuid not null,
    organization_id uuid not null,
    foreign key (organization_id, outlay_id) references entries (organization_id, id),
    foreign key (organization_id, payment_id) references entries (organization_id, id)
);
create index settlements_payment on settlements (payment_id);

-- A payment is of as much as the outlays it pays, all of which stand and
-- none of which was bought after it. Checked as the transaction ends.
create function check_settlements() returns trigger language plpgsql as $$
declare
    payment uuid;
    reversed boolean;
begin
    foreach payment in array array_remove(array[old.payment_id, new.payment_id], null) loop
        reversed := exists (select from entries where reverses = payment);
        if not exists (select from settlements where payment_id = payment) then
            continue when reversed;
            raise exception 'payment % pays nothing', payment;
        end if;
        if reversed
            or (select kind from entries where id = payment) <> 'payment'
            or (select amount from postings where entry_id = payment and line = 0)
                is distinct from (select sum(p.amount)
                                  from settlements s join postings p
                                       on p.entry_id = s.outlay_id and p.line = 0
                                  where s.payment_id = payment)
            or exists (select from settlements s
                            join entries e on e.id = s.outlay_id
                            join entries paid on paid.id = s.payment_id
                       where s.payment_id = payment
                           and (e.kind <> 'outlay' or e.day > paid.day
                                or exists (select from entries x where x.reverses = e.id))) then
            raise exception 'payment % is not of its outlays', payment;
        end if;
    end loop;
    return null;
end $$;
create constraint trigger settlements_add_up after insert or update or delete on settlements
    deferrable initially deferred for each row execute function check_settlements();

-- What is reversed neither pays nor is paid.
create function check_reversal() returns trigger language plpgsql as $$
begin
    if exists (select from settlements where new.reverses in (outlay_id, payment_id)) then
        raise exception 'entry % is reversed, but settled', new.reverses;
    end if;
    return null;
end $$;
create constraint trigger entries_unsettled after insert on entries
    deferrable initially deferred for each row when (new.reverses is not null)
    execute function check_reversal();

-- Files from the bank, and the transactions in them.
create table bank_imports (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    account_id      uuid not null,
    file            text not null,
    imported_by     uuid not null references users,
    imported_at     timestamptz not null default now(),
    unique (organization_id, account_id, id),
    foreign key (organization_id, account_id) references accounts (organization_id, id)
);
create table bank_lines (
    id              uuid primary key default gen_random_uuid(),
    organization_id uuid not null references organizations,
    import_id       uuid not null,
    account_id      uuid not null,
    -- Where it was in the file.
    position        integer not null,
    day             date not null,
    description     text not null,
    -- What it does to the account.
    amount          bigint not null check (amount <> 0),
    -- What records it, if it is recorded; `skipped` if it is not to be.
    entry_id        uuid,
    skipped         boolean not null default false,
    unique (entry_id, account_id),
    foreign key (organization_id, account_id, import_id)
        references bank_imports (organization_id, account_id, id) on delete cascade,
    foreign key (organization_id, entry_id) references entries (organization_id, id),
    check (entry_id is null or not skipped)
);
create index bank_lines_day on bank_lines (organization_id, day);
create index bank_lines_import on bank_lines (import_id);
