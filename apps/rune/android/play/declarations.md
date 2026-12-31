# Google Play declarations

Draft answers for **App content** in Play Console, checked against Bubsie
0.10.0 on December 30, 2026. They are statements by Hellotimber, LLC, so an
owner reads and submits each one. Check them again when the app starts
collecting something new or adds a library.

## Quick ones

| Form               | Answer                                                 | Why                                                                                  |
| ------------------ | ------------------------------------------------------ | ------------------------------------------------------------------------------------ |
| Privacy policy     | `https://bubsie.app/privacy`                           | Opens signed out                                                                     |
| Ads                | No                                                     | No ad library in the app                                                             |
| Advertising ID     | No                                                     | The release manifest doesn't ask for it                                              |
| Government apps    | No                                                     |                                                                                      |
| Financial features | None                                                   | Free, with no purchases                                                              |
| Sign in details    | Saved December 30, 2026                                | See [review access](../../STORE-LAUNCH.md#review-access)                             |
| Target audience    | 18 and over. Not designed for or appealing to children | The policy says Bubsie is for adult caregivers                                       |
| Health apps        | Sleep Management. Nutrition and Weight Management      | Sleep timers and totals. Feeds and WHO weight charts. Not a regulated medical device |
| Trader status      | Applies. Saved December 30, 2026                       | The account is declared as a trader, and the owner confirmed it for Bubsie           |

## Content rating

Category: the utility, productivity, communication or other group.

- Violence, fear, sexual content, language, drugs, gambling: **No** to all.
- Can users interact or exchange content? **Yes.** Caregivers in a family see
  each other's entries and notes. There is no public content and no way to
  meet strangers.
- Does it share the user's location? **No.**
- Can users buy digital goods? **No.**

## Data safety

- Does the app collect or share required data types? **Yes**
- Is all collected data encrypted in transit? **Yes**, from the release after 0.10.0. See below
- How do people create an account? **Username and other authentication**, which
  covers email link, email code and passkey
- Account deletion address: `https://bubsie.app/account/delete`
- Can people ask to delete some data without deleting the account? **No.** They
  can remove entries, but sync records can keep earlier versions until the
  account is deleted.

Collected, not shared, and not processed only in memory:

| Data type                                  | What it is                                         | Required?                                   | Purposes                              |
| ------------------------------------------ | -------------------------------------------------- | ------------------------------------------- | ------------------------------------- |
| Personal info: Email address               | Sign-in, and a caregiver you invite                | Required                                    | App functionality, account management |
| Personal info: User IDs                    | Account ID                                         | Required                                    | App functionality, account management |
| Personal info: Name                        | Your name (optional), your baby's name or nickname | Required, because a baby needs a name       | App functionality                     |
| Personal info: Other info                  | Baby's birth date, and gender if you add it        | Required, because a baby needs a birth date | App functionality                     |
| Health and fitness: Health info            | Feeds, sleep, diapers, pumping and measurements    | Optional                                    | App functionality                     |
| App activity: Other user-generated content | Notes                                              | Optional                                    | App functionality                     |

Everything else is **not collected**: location, financial details, messages,
photos, contacts, files, browsing, app interactions, crash logs, diagnostics
and device IDs. The app has no analytics or crash reporting library.

**Why nothing counts as shared.** Google leaves out transfers to providers who
only act for us, and transfers the user starts and expects. Hosting, Cloudflare
and the email service are the first kind. Inviting a caregiver is the second.

## Confirm before submitting

1. **Encryption in transit.** Answer **Yes** once the release that requires HTTPS
   is out. 0.10.0 still accepts an `http://` address for someone's own server.
   Later releases refuse it, except for a server on the phone itself. A certificate someone chose to trust is still an
   encrypted connection.
2. **Providers.** Hosting, Cloudflare, backups and the email service handle data
   only on our instructions, under terms that say so.
3. **Server logs.** Neither service writes IP addresses to its own logs. Check
   that the proxy and Cloudflare don't keep them for anything but security.
4. **Support address.** Someone reads accounts@hellotimber.com.
