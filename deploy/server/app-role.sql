-- The role the server connects as, kvittert, and its database of the same
-- name: no superuser, and the owner of the database and of all in it, which
-- it needs to migrate it. Run by ./up as the superuser, postgres, each time:
-- it makes what is missing. The password is set after.
--
-- What the role owns, it may change: it could put functions in the path of
-- the superuser, to run as the superuser. So the superuser never goes into
-- that database, but stays in the database postgres, here and in ./restore.
set search_path = pg_catalog, pg_temp;

select 'create role kvittert'
where not exists (select from pg_roles where rolname = 'kvittert')
\gexec

alter role kvittert
    with login nosuperuser nocreatedb nocreaterole noreplication nobypassrls inherit;

select 'create database kvittert owner kvittert'
where not exists (select from pg_database where datname = 'kvittert')
\gexec

-- Of the databases that are not its own, as by default anyone may.
revoke connect, temporary on database postgres, template1 from public;
