-- The role the server connects as, ledger, and its database of the same
-- name: no superuser, and the owner of the database and of all in it, which
-- it needs to migrate it. Run by ./up as the superuser, postgres, each time:
-- it makes what is missing. The password is set after.
--
-- What the role owns, it may change: it could put functions in the path of
-- the superuser, to run as the superuser. So the superuser never goes into
-- that database, but stays in the database postgres, here and in ./restore.
set search_path = pg_catalog, pg_temp;

select 'create role ledger'
where not exists (select from pg_roles where rolname = 'ledger')
\gexec

alter role ledger
    with login nosuperuser nocreatedb nocreaterole noreplication nobypassrls inherit;

select 'create database ledger owner ledger'
where not exists (select from pg_database where datname = 'ledger')
\gexec

-- Of the databases that are not its own, as by default anyone may.
revoke connect, temporary on database postgres, template1 from public;
