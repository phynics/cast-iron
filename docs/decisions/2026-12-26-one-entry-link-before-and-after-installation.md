---
title: "One entry link before and after installation"
date: 2026-12-26
status: current
superseded_by: []
issues: [1257]
prs: []
area: install-offline
---

# One entry link before and after installation, 2026-12-26

Share the deployment address with the permanent entry id and, optionally, the heading key.
Prepared Cast Iron uses the public site. A shared rule leaves book selections, character
choices and the reader’s position private. Existing share actions for book sets and builds
keep their own addresses.

The installed app and the website already understand the same fragment. The platform
chooses which window opens it. The share sheet, Copy and a selectable link work independently.
A reader whose chat opens a separate browser can paste the link on Home in the installed app.
That action only follows entry links for this deployment or the public site.

A reader without an active or pending library can open a plain entry online. Use the existing
shell so old links and installed workers keep working at any deployment depth. Read one
validated manifest, its catalog and legal notices, and the file containing the entry.
Look up aliases only for an id absent from the catalog. Check each file before rendering
typed content. Keep this data in memory for the visit, separate from library installation.
A retry starts with a new manifest in case publication changed during the visit.

Keep the same address through an optional full download. Book positions, class choices and
other screens still use normal setup. Recovery and the installed library always take priority.
An older offline library may lack a newly published rule. Offer its usual update action and
never fetch a missing entry behind the reader’s back.

The visitor article uses `into_fresh` at the page boundary (rule 2). Its loading state
settles once per page and the notices build on first opening (rule 1). Moving between
headings keeps the article mounted.
