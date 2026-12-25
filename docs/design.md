# Design

Accounts for a parents' council (FAU): what comes in and goes out, by account and activity, with the receipts,
and the yearly accounts. The stack and look are those of Årshjul: Axum, SQLx and
PostgreSQL behind a Vue 3 UI.

Status: all of [what to build](#what-to-build-in-order) is built.

## Names

People see **Kvittert**, in English too: receipted, and settled. _Regnskap_ (accounts) is only what they keep in it.
In code it is `kvittert` too: the crate, the image, the database, and the settings, which begin with `KVITTERT_`.
A ledger there is only what bookkeeping calls one: the general ledger, or the accounts of an organization, `/ledgers`.

## Decisions

| Question             | Decision                                                                                |
| -------------------- | --------------------------------------------------------------------------------------- |
| Who has access       | Only those invited, most likely from the board. Nobody can ask for access               |
| Who records          | The treasurer, also receipts that others send by email, message or on paper             |
| Approval of expenses | None. All who have access see everything, and changes are logged                        |
| Payments             | Made in the bank. The app gives an ID to write in the payment, and moves no money       |
| Year                 | The school year, from 1 August to 31 July, called 2026/27. The first month is a setting |
| Transactions         | A CSV file from DNB's online bank, uploaded by the treasurer                            |
| Vipps                | An account of its own, as the money reaches the bank some days later                    |
| Organizations        | Several, each with accounts and people of its own. One is all most people ever see      |
| When things count    | On the day of the purchase or sale. What is owed to those who paid is a debt until then |
| History              | Only the wording of an entry changes. Anything else is reversed and recorded again      |

The accounts begin on 1 August 2026, with the balances of that day. What has happened since is recorded
afterwards, so that the first yearly report is whole.

Left out: claims from parents, payment files, invoicing, payroll, VAT and direct connections to the bank.

**No API from DNB.** Its account API is only for licensed third parties, also for a customer's own accounts, and
its commercial APIs have no transactions (developer.dnb.no, read in December 2026). A licensed go-between such as
Enable Banking could fetch them, if its free use covers an organization. It would be one more source of the same
lines, so nothing but the import would change.

## Who may do what

| Role          | May                                                                             |
| ------------- | ------------------------------------------------------------------------------- |
| Viewer        | See everything, receipts included, and export. For the board and the auditor    |
| Treasurer     | Also record and correct, keep accounts, activities and budget, and close a year |
| Administrator | Invite and remove people, set their roles, and open a closed year               |

Everyone who is in can see. Treasurer and administrator are given separately, and one person can be both. An
organization always has an administrator, and is told to have two.

**Invitations.** An administrator makes a link for one person, to be used once within 7 days, and sends it
themselves. Whoever opens it signs in with Google, Microsoft, GitHub or Dex, and that account gets the access.
The administrator sees which account took it, and can withdraw it. Email addresses are not used to match, as
Årshjul's sign-in can vouch for only some of them.

Anyone else who signs in is turned away, and nothing is kept of them. Whoever is removed loses access at once.
Their name stays on what they recorded. Invitations made by someone who is removed, or no longer an
administrator, are withdrawn if unused, and so are those made on the server (below), as they could be a way back
in.

**The first administrator** is named in the configuration, by email, as in Årshjul (`KVITTERT_OPERATOR_EMAILS`).
Those named there can make organizations, but see the accounts only of those they are members of.

If the only administrator loses their account, nobody there can invite another. The People page therefore asks for
a second one. **The way back in** is a command on the server, `kvittert invite-administrator`, which makes a link of
the same kind. It also makes a member an administrator, as it is likely the treasurer who is left. It is not in the
application, for nobody to let themselves in there with a click; who has the server can read the database anyhow.
The People page shows such a link, and who used it, and the log has it as made by nobody who was signed in.

## Model

- An **account** is where money is: bank, savings, Vipps or cash. It has a number and an opening balance. One more,
  **owed for expenses**, is made with the organization, and is what it owes those who have paid for something.
- A **category** is of income or expense, such as "Kiosk" or "Food", and has a number.
- An **activity** is what money is for, such as a summer party or a weekly club. It can have a date, but need not,
  and goes on from year to year until it is closed. It has a page with its income, expenses and result.
- An **entry** has an ID, a date, a description, and lines of amount, category and perhaps activity. One receipt can
  thus be split between activities. It is one of:

| Kind     | Is                                                   | Debit             | Credit            |
| -------- | ---------------------------------------------------- | ----------------- | ----------------- |
| Outlay   | What someone paid themselves, and is to be paid back | Category          | Owed for expenses |
| Payment  | Paying back one or more outlays                      | Owed for expenses | Account           |
| Expense  | What was paid from an account at once                | Category          | Account           |
| Income   | What came in                                         | Account           | Category          |
| Transfer | Between accounts, perhaps with a fee                 | Account (and fee) | Account           |
| Reversal | What undoes another                                  | As that, turned   | As that, turned   |

- A **receipt** is a PDF, JPEG, PNG or WebP file. An entry can have several. It cannot be replaced once the entry
  is posted. An outlay or expense without one needs an explanation.
- A **bank line** is a transaction from the bank's file. It is linked to the entry that records it, or set aside.

Bookkeeping is double-entry: each entry has postings that add up to zero, which the database enforces. The
treasurer never has to choose debit or credit, but each entry shows them. Amounts are whole øre.

### Numbers

Accounts and categories are numbered as in the Norwegian standard chart: 1000 to 1999 for where money is, 2000 to
2999 for debt, 3000 to 3999 for income, and 4000 to 8999 for expenses. No two have the same.

### Correcting

Of an entry only the **wording** can change: what it was, who it was with, and why there is no receipt. It keeps
its ID, tells who changed that, when, and what it said before, and is as fixed as the rest once it is reversed or its year is closed.
The database refuses any other change. To **correct** anything else, the treasurer changes a copy of it: the
wrong one is reversed and the right one recorded, together, and the receipts are of both. To **reverse** one is to
undo it only, with a reason. A reversal is an entry with an ID of its own, on the same day as what it undoes, so
that nothing is left of it in any year or activity. Receipts can be added to an entry later, but not removed.

A category or an activity can be made where it is chosen, on an entry and in a budget, without leaving what is
written. It is there from then on, also if the entry is not recorded. Accounts are made in the settings only, as
they need the right opening balance.

Accounts, categories and activities are closed rather than deleted, but for those that nothing is of: no entry,
also not one that is reversed, and no file from the bank. An opening balance can be corrected until a year is
closed, which is logged.
What IDs begin with, and the first day of the accounts, are settled once something is recorded or a year
is closed.

A paid outlay can be corrected as long as it is still an outlay of the same amount: the payment then is of the new
one. For anything else, the payment is reversed first. No payment is from before the purchase.

### Paying someone back

1. The treasurer adds the receipt, and fills in who paid, the date of the purchase, amount, category, activity, and
   the account it is to be paid from. It is posted at once, and stands as **to be paid**.
2. The outlay shows its ID, with a button to copy it. The treasurer writes it in the message field of the payment
   in the bank.
3. Once it is paid, they say so on the page of the outlay, or by matching the transaction from the bank. One
   payment can be of several outlays, each in full.

### Transactions from the bank

The treasurer downloads a CSV file in the online bank, of one account or of several, and uploads it. The browser
reads the file and shows what it found on each account, and they can choose the columns themselves if it guessed
wrong, as banks change these files without saying so. The server gets only day, text and amount, and what the
file has of each account: its number, and what there is on it after the last transaction. A file of several
accounts does not tell the latter, so one may write it. Such a file is added to all of its accounts or to none,
but for those one leaves out. One is warned if what was read does not come to the sums in the file.

The first file of an account gives it its number, unless one has written it under Setup. From then on, its files
choose the account by themselves, and what is of one account is refused for another. The number goes if that first
file is undone, as it may have been of another account.

Files may overlap. As the lines have no ID, they are counted: of those with the same day, text and amount, only as
many are added as the file has more of than are there. Those from before the accounts begin, or of a day to come,
are left out. An upload can be undone while none of its lines are linked.

For each line, the app suggests what it is:

1. The outlays whose IDs are in the text, if they come to the amount.
2. A transfer to or from the account of the organization whose number is in the text: the one that is recorded, as
   from the file of the other account, or else a new one.
3. An entry of the same amount on that account within a few days, which no line is linked to, of the one whose name
   is in the text.
4. What is owed to the one whose name is in the text: the only outlay of that amount, or all of them together.
5. Any other entry of the same amount on that account within a few days.
6. The only unpaid outlay of that amount, unless the text has the name of someone else who is owed.

An outlay is not guessed for a text that has the ID of another. The file from DNB Bedrift may have no more than the
name of who is paid, without the message, so the ID alone is not enough.

The treasurer confirms, one by one or all that is suggested after looking over it, or records the line as something
new, with day, amount and account filled in. A line that is not for the accounts is set aside. An entry and its line
must be of the same amount on the same account. If the entry is reversed, the line is again to be recorded.

### Checking against the bank

The file from DNB Bedrift has the balance it begins with, and what came in and went out. Together they are the
balance at the end of the day of the last transaction, which is kept if the transactions that were read come to the
same sum. "Disponibelt beløp" is not used, as it can have a credit or what is reserved.

The page of the bank compares the latest balance of each account with the accounts of that day. If they differ, it
tells what of: transactions not recorded, set aside, or recorded on a later day, and entries that the bank has on a
later day, or that no transaction is linked to. What is left is unexplained: another opening balance, or
transactions that are not uploaded.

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

- Sales are recorded in full as income to the Vipps account, on the day of the sale.
- When the money reaches the bank, the treasurer records a **transfer**: what arrived, and any fee. The app moves
  the full amount from Vipps to the bank, and posts the fee as an expense, on an activity if one is chosen.
- What is left on the Vipps account is what is on its way.
- Fees that are invoiced rather than withheld are recorded as any other expense.

So an activity has its income at once, and what is on its way on 31 July is in the balance of the right year.

### Closing a year

The treasurer closes a year on the page of its reports once it is over, the first one first. A list shows what
remains on its last day. Two things stop the closing:

- transactions of the bank that are neither recorded nor set aside
- an account that does not match the bank. What the bank had on the last day is a balance from then or later, less
  what came after that day, and one that matches is enough. Without one, the latest balance before it is compared
  as of its own day. What the bank has on the other side of that day than the accounts do, such as a payment of
  31 July that it has on 2 August, is known and does not count. What is
  set aside is either not in the accounts or is there otherwise, such as one told of twice, and the account matches
  if it does either way. The list tells of the
  entries that no transaction is linked to, and what is unexplained

The rest is only told: accounts that the bank has told no balance of, or none from the last day or later,
money on its way from Vipps, cash, outlays that were not paid yet, and purchases with an explanation in place of a
receipt.

Once closed, nothing can be recorded, corrected or reversed on a day of the year, and no opening balance changes,
which the database refuses as well. Balances carry on by themselves. What does not change the figures still can: an
outlay from it is paid in the next year, receipts are added, transactions are linked, and accounts, categories and
activities get other names.

What was left out is recorded in the open year. If the bank tells of it with a day of the closed one, the first open
day is proposed. For what is wrong, an administrator opens the last closed year
again, with a reason that is logged.

### Budget

A year can have a budget, and need not: without one, nothing is told of it anywhere but where to make it. Each
line is an amount of a category, for an activity or for none, as the lines of entries are. So what was planned is
compared with what came in the same two ways: by category in the yearly accounts, and by activity on its page.
What has no budget is told to have none, rather than to be over it.

- It stops nothing from being recorded, and does not touch balances.
- The treasurer writes it, from nothing or from the budget or the accounts of the year before. What was for an
  activity of a day then is for the one of the same name now, or left out, which is told. Everyone with
  access can see it. The next year can have one before it begins, for the yearly meeting.
- It can change through the year, each change is logged, and it stays once the year is closed.
- A difference is what came less what was planned, so that less than nothing is worse than planned, also for
  expenses.

## Reports

Each is of a year, is shown on a page, and can be printed or saved as a PDF by the browser, or downloaded as a CSV
file that spreadsheets open.

| Report           | Has                                                                         |
| ---------------- | --------------------------------------------------------------------------- |
| Income statement | Each category with this year and the last, and the result                   |
| Balance sheet    | Each account at the start and end of the year, what is owed, and equity     |
| Activities       | Income, expenses and result of each activity, by category                   |
| General ledger   | Each account and category with all its postings, and the balance after each |
| Journal          | All entries by number, with debit and credit                                |

The first three are printed together as the accounts for the yearly meeting, with lines to sign. They have no names
of those paid back. As in Årshjul, text that begins as a formula is defused in spreadsheets.

Equity is not posted to: it is the opening balances and the results since.

All of a year can be saved as one ZIP file, for the auditor, the archive and the next treasurer: the reports as CSV
files, and each receipt named by its entry, as `Kvitteringer/FAU-142 Pizza.pdf`. The browser makes it, from the same
rows as the reports, and stores the receipts as they are, as pictures and PDFs are compressed already. If one of
them does not come, there is no file, rather than one that lacks something.

## Screens

- **Overview**: balance of each account, what is owed, what is to be done, the result of the year so far, and the
  latest entries. Until the accounts are in use, it tells the treasurer what to begin with.
- **Entries**: a table of all in a year, with search and filters.
- **Outlays**: those to be paid, with IDs to copy, and those paid.
- **Activities**, and a page for each.
- **Bank**: transactions to be recorded, and the upload.
- **Reports** and **Settings**.

The look, controls and dialogs are Årshjul's, light and dark, in Norwegian and English. Adding a receipt and
finding an ID must work well on a phone.

## Several organizations

Other school parent boards can keep their accounts in the same installation. Each table has its organization,
and foreign keys include it, so that nothing can refer across. Roles are of a person in an organization. Every
request is checked against it, and tests try each one from another organization.

**Which one is in the address**: all pages of an organization begin with its ID, and its name is at the top of
each. To go to another loads the page anew, so that nothing of the one is left in the other. An address without
an ID is of the only one that someone has access to. Who has several chooses at `/ledgers`.

An administrator can **change its name**, on the People page, and so can who makes organizations, at `/ledgers`.
It is logged, and the People page tells who did it last. The address and what IDs begin with do not follow it.
Reports have the name of today, also those of earlier years.

**Made by who runs the server**, those in `KVITTERT_OPERATOR_EMAILS`, for themselves or for someone else. In the
latter case they get a link for its first administrator, and never have access themselves. Until that is used,
they can make a new link in place of it, or withdraw the organization. After that they see of it only its name,
when it was made, how many receipts it has, and how much room those take, and can change only the name. Whoever
runs the server could still read the database and its backups, so it takes an agreement with the others on how
their data is handled.

**How much room each takes** is at `/ledgers` for them, and on the People page for the organization's own
administrators. It counts the receipts, which are nearly all there is. Their sizes are stored, so it is summed
when asked for. There is no limit for each, as it could stop a treasurer midway.

Not made yet: deleting all that is of an organization that leaves. A backup is of all of them, and so is
restoring it.

This differs from Årshjul, which has one organization for each installation.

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
`deploy/server`, which is Årshjul's server setup, but for what only Årshjul needs. Nothing is deleted for five
years after the end of a year, as the bookkeeping act asks of those it covers. Whether it covers a small FAU is
not settled, but five years is a sensible rule regardless.

## What to build, in order

1. Shared sign-in, server skeleton, Compose stacks for demo and tests, invitations and roles.
2. Accounts, categories, activities, and entries with receipts and IDs.
3. Outlays and payments, transfers, numbers, and transactions from the bank's file.
4. Reports, and checking against the bank.
5. Closing a year, and budget.
6. Server setup with backups. Done, before 5.

Later: deleting an organization, links to Årshjul, and fetching transactions through a licensed go-between.
