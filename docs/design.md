# Design

Accounts for a parents' council (FAU): what comes in and goes out, by account, category and event, with the
receipts, and a report for the yearly meeting. The stack and look are those of Årshjul: Axum, SQLx and
PostgreSQL behind a Vue 3 UI.

Status: steps 1 and 2 of [what to build](#what-to-build-in-order) are built. The rest is to come.

## Names

People see **Regnskap**, or **Accounts** in English. In code it is `ledger`: the crate, the image, the database,
and the settings, which begin with `LEDGER_`.

## Decisions

| Question             | Decision                                                                                |
| -------------------- | --------------------------------------------------------------------------------------- |
| Who has access       | Only those invited, most likely from the board. Nobody can ask for access               |
| Who records          | The treasurer, also receipts that others send by email, message or on paper             |
| Approval of expenses | None. All who have access see everything, and changes are logged                        |
| Payments             | Made in the bank. The app gives an ID to write in the payment, and moves no money       |
| Year                 | The school year, from 1 August to 31 July, called 2026/27. The first month is a setting |
| Vipps                | An account of its own, as the money reaches the bank some days later                    |
| Organizations        | One for now, but each table belongs to an organization from the start                   |
| When things count    | When money moves. What is still to be paid is listed beside the result                  |
| History              | What is posted is never changed or deleted, but reversed and recorded again             |

The accounts begin on 1 August 2026, with the balances of that day. What has happened since is recorded
afterwards, so that the first yearly report is whole.

Everything is recorded by hand. Importing the bank's CSV, and matching payments by ID, is left for if that turns
out to be too much work.

Left out: claims from parents, payment files, invoicing, payroll, VAT and direct connections to the bank.

## Who may do what

| Role          | May                                                                          |
| ------------- | ---------------------------------------------------------------------------- |
| Viewer        | See everything, receipts included, and export. For the board and the auditor |
| Treasurer     | Also record and correct, keep accounts, events and budget, and close a year  |
| Administrator | Invite and remove people, set their roles, and open a closed year            |

Everyone who is in can see. Treasurer and administrator are given separately, and one person can be both. An
organization always has an administrator, and is told to have two.

**Invitations.** An administrator makes a link for one person, to be used once within 7 days, and sends it
themselves. Whoever opens it signs in with Google, Microsoft, GitHub or Dex, and that account gets the access.
The administrator sees which account took it, and can withdraw it. Email addresses are not used to match, as
Årshjul's sign-in can vouch for only some of them.

Anyone else who signs in is turned away, and nothing is kept of them. Whoever is removed loses access at once.
Their name stays on what they recorded. Invitations made by someone who is removed, or no longer an administrator,
are withdrawn if unused, as they could be a way back in.

**The first administrator** is named in the configuration, by email, as in Årshjul (`LEDGER_OPERATOR_EMAILS`).
Those named there can make organizations, but see the accounts only of those they are members of.

If the only administrator loses their account, nobody can invite another: that takes a change in the database.
The People page therefore asks for a second one.

## Model

- An **account** is where money is: bank, savings, Vipps or cash. It has an opening balance.
- A **category** is of income or expense, such as "Kiosk" or "Food".
- An **event** has a name, a date and a school year. It has a page with its income, expenses, result, receipts,
  budget, and what is still to be paid. It can be copied to a new year, without its entries.
- An **entry** is money in, money out or a transfer. It has an ID, a date, a description, an account, and one or
  more lines of amount, category and perhaps event. One receipt can thus be split between events.
- A **receipt** is a PDF, JPEG, PNG or WebP file. An entry can have several. It cannot be replaced once the entry
  is posted. An expense without one needs an explanation.
- A **budget** has an amount for each category, for the year as a whole and for each event.

Underneath, bookkeeping is double-entry: each entry has postings that add up to zero, which the database
enforces. People never see debit and credit. Amounts are whole øre.

### Correcting

An entry is never changed, which the database refuses. To **correct** one, the treasurer changes a copy of it: the
wrong one is reversed and the right one recorded, together, and the receipts are of both. To **reverse** one is to
undo it only, with a reason. A reversal is an entry with an ID of its own, on the same day as what it undoes, so
that nothing is left of it in any year or event. Receipts can be added to an entry later, but not removed.

Accounts and categories are closed rather than deleted. An opening balance can be corrected, which is logged. What
IDs begin with, and the first day of the accounts, are settled once something is recorded.

### Paying someone back

1. The treasurer adds the receipt: a file dragged in, a picture pasted, or a photo from the phone.
2. They fill in amount, date of purchase, category, event and who paid.
3. They choose **Already paid**, which posts it, or **To be reimbursed**, which puts it under To pay.
4. To pay shows the **payment ID**, with a button to copy it. The treasurer writes it in the message field of the
   payment in the bank.
5. Once paid, they mark it so, with the date and account. Only then is it posted, on the date of the payment.

What is under To pay can be changed or cancelled, which is logged. Several receipts for one person can be one
entry, so that one payment has one ID.

### The ID

Such as `FAU-142`: a prefix chosen for the organization, and a number.

- It is the same everywhere: in the bank, in lists, on paper, and in the names of exported receipts. There is no
  separate voucher number.
- Every entry gets one when saved, also income and transfers. Cancelled ones keep theirs, so that no number is
  missing.
- Numbers go on from one year to the next. An expense from June that is paid in August thus has an ID that is
  right in both years.
- It is plain text for the message field, not a KID. A KID belongs to an agreement that the one who is paid has
  with their bank, which parents do not have.

### Vipps

- Sales are recorded in full as income to the Vipps account, on the day of the event.
- When the money reaches the bank, the treasurer records a **payout**: what arrived, and any fee. The app moves
  the full amount from Vipps to the bank, and posts the fee as an expense, on the event if one is chosen.
- What is left on the Vipps account is what is on its way. The overview tells of money there for over 7 days.
- Fees that are invoiced rather than withheld are recorded as any other expense.

So an event has its income at once, and what is on its way on 31 July is in the balance of the right year.

### Checking against the bank

The treasurer enters the balance of an account on a date, from its statement, which can be attached. The app
shows the difference from the accounts, and when each account was last checked.

### Closing a year

A list shows what remains: expenses with neither receipt nor explanation, what is still to be paid, accounts not
checked on the last day, and money on its way from Vipps. Only accounts that do not match stop the closing.

Once closed, nothing can be posted in the year. Balances carry on by themselves. A mistake found later is
corrected in the open year, or an administrator opens the closed one, with a reason that is logged.

## Exports

| Format | For                | Has                                                                                                                                                       |
| ------ | ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PDF    | The yearly meeting | Result by category with budget and last year, result of each event, balance of each account at start and end, what is still to be paid, and lines to sign |
| CSV    | Lists to work on   | All entries of the year                                                                                                                                   |
| ZIP    | The auditor        | The PDF, the CSV, all receipts named by ID, the change log, and a list of payments to the treasurer                                                       |

The PDF has no names of those paid back. It is made by the server, as the ZIP needs it too. As in Årshjul, text
that begins as a formula is defused in spreadsheets.

## Screens

- **Overview**: balance of each account, result so far against budget, what is to be paid, and what needs attention.
- **Entries**: all of a year, with search by text, ID and amount, and filters by account, category and event.
- **To pay**: with IDs to copy.
- **Events**, and a page for each.
- **Reports**: year, budget, closing and exports.
- **Settings**: accounts, categories, people and organization.

The look, controls and dialogs are Årshjul's, light and dark, in Norwegian and English. Adding a receipt and
finding a payment ID must work well on a phone.

## Several organizations

Only one is shown for now, with nothing in the UI about others. But each table has its organization, and foreign
keys include it, so that nothing can refer across. Roles are of a person in an organization. Every request is
checked against it, and tests try each one from another organization. A choice of organization is added to the UI
when there is a second, and until then the server refuses to make one.

This differs from Årshjul, which has one organization for each installation. Adding it later would mean
rewriting accounts that are meant never to change.

## Sign-in

Årshjul's design says that sign-in is the first thing to share if a third application comes, and this is it. It
is a crate of its own, `sign-in`: the providers, the cookies, and finding out who someone is. Who is let in
differs, and stays in each application, as do the sessions in its database. Årshjul and arkitektur can move to it
afterwards, one at a time, and it then gets a repository of its own.

A session says only who someone is. What they may do is looked up for each request, so that a change of roles or
a removal counts at once. A sign-in that is under way is sealed with a key made as the server starts: it does not
outlast a restart, and there can be only one server.

## Keeping data

Receipts are in the database, so that one backup has everything. The nightly backup and restore are those of
Årshjul's server setup. Nothing is deleted for five years after the end of a year, as the bookkeeping act asks of
those it covers. Whether it covers a small FAU is not settled, but five years is a sensible rule regardless.

## What to build, in order

1. Shared sign-in, server skeleton, Compose stacks for demo and tests, invitations and roles.
2. Accounts, categories, events and entries with receipts and IDs.
3. To pay, transfers and Vipps payouts.
4. Budget, overview and event pages.
5. Checking against the bank, closing a year, and exports.
6. Server setup with backups.

Later: a choice of organization, and links to Årshjul.
