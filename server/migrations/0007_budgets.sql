-- What is planned for a year, which need not be anything: of a category, for
-- an activity or for none. The accounts do not depend on it.
create table budget_lines (
    organization_id uuid not null references organizations,
    -- That it begins in.
    year            integer not null check (year between 2000 and 2100),
    category_id     uuid not null,
    activity_id     uuid,
    -- More than nothing, whichever way the money goes.
    amount          bigint not null check (amount > 0),
    foreign key (organization_id, category_id) references categories (organization_id, id),
    foreign key (organization_id, activity_id) references activities (organization_id, id),
    unique nulls not distinct (organization_id, year, category_id, activity_id)
);
create index budget_lines_category on budget_lines (category_id);
create index budget_lines_activity on budget_lines (activity_id);

-- That of a closed year stays, as the accounts it is compared with.
create function check_budget_is_open() returns trigger language plpgsql as $$
begin
    if exists (select from closed_years
               where (organization_id, extract(year from first_day)) in (
                   (old.organization_id, old.year), (new.organization_id, new.year))) then
        raise exception 'the budget of a closed year stays';
    end if;
    return coalesce(new, old);
end $$;
create trigger budget_lines_in_open_years before insert or update or delete on budget_lines
    for each row execute function check_budget_is_open();
