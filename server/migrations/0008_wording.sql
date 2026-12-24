-- The wording of an entry can change, but nothing that the accounts are made
-- of, and not once its year is closed. What it was is kept among the changes.
drop trigger entries_stay on entries;
create trigger entries_stay before delete or truncate on entries
    for each statement execute function refuse_change();

create function check_only_wording() returns trigger language plpgsql as $$
declare
    wording constant text[] := array['description', 'party', 'no_receipt'];
begin
    if to_jsonb(old) - wording <> to_jsonb(new) - wording
        or (old.no_receipt is null) <> (new.no_receipt is null) then
        raise exception 'only the wording of entry % can change', old.number;
    end if;
    return new;
end $$;
create trigger entries_keep_all_but_wording before update on entries
    for each row execute function check_only_wording();
create trigger entries_reworded_in_open_years before update on entries
    for each row execute function check_year_is_open();

create index changes_reworded on changes ((detail ->> 'entry'), id)
    where kind = 'entry_reworded';
