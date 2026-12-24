-- The years whose accounts are done, from the first on with none left out. To
-- open one again takes away its row: changes has who did, and why.
create table closed_years (
    organization_id uuid not null references organizations,
    first_day       date not null,
    last_day        date not null check (last_day > first_day),
    closed_by       uuid not null references users,
    closed_at       timestamptz not null default now(),
    primary key (organization_id, last_day)
);

-- What the accounts of a closed year say stays as it is.
create function check_year_is_open() returns trigger language plpgsql as $$
begin
    if exists (select from closed_years
               where organization_id = new.organization_id and last_day >= new.day) then
        raise exception 'the year of entry % is closed', new.number;
    end if;
    return new;
end $$;
create trigger entries_in_open_years before insert on entries
    for each row execute function check_year_is_open();

-- As do the balances that they begin with.
create function check_opening() returns trigger language plpgsql as $$
begin
    if coalesce(old.opening, 0) <> coalesce(new.opening, 0)
        and exists (select from closed_years
                    where organization_id = coalesce(new.organization_id, old.organization_id)) then
        raise exception 'a closed year begins with this balance';
    end if;
    return coalesce(new, old);
end $$;
create trigger accounts_keep_opening before insert or update or delete on accounts
    for each row execute function check_opening();
