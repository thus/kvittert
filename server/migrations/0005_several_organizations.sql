-- One that was made for someone who never came, and is offered to nobody any
-- more. It is kept, with what was done in it, but has neither members nor
-- invitations.
alter table organizations add column withdrawn_at timestamptz;
