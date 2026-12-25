-- Links for an administrator can also be made on the server, for an
-- organization whose own have all lost their access. Nobody signed in makes
-- them, which is what null means.
alter table invitations alter column created_by drop not null;
alter table changes alter column user_id drop not null;
