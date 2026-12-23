-- The number an account has in the bank, which tells what a file is of, and
-- which transactions are between accounts of the organization.
alter table accounts
    add column bank_number text check (bank_number ~ '^[0-9]{11}$'),
    add constraint accounts_bank_number_kind_check
        check (bank_number is null or kind in ('bank', 'savings'));
create unique index accounts_bank_number on accounts (organization_id, bank_number);

-- What the bank says there was on the account at the end of a day, to check
-- the accounts against.
alter table bank_imports
    add column balance bigint,
    add column balance_day date,
    -- What the account got as its number from the file, to be taken back with it.
    add column bank_number text,
    add constraint bank_imports_balance_check check ((balance is null) = (balance_day is null));
