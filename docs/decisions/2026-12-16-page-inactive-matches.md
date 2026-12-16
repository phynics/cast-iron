---
title: "Page active and inactive search matches separately"
date: 2026-12-16
status: current
superseded_by: []
issues: [832]
prs: []
area: search
---

# Page active and inactive search matches separately

When active matches fill several pages, revealing inactive books should give the reader
a result immediately. Rendering every preceding active match could require thousands of
rows. Full Search gives each set the same page allowance and keeps active groups first.
Show more advances both sets. Hide keeps the active pages already requested.

Show keeps focus so the reader can undo it. When both sets appear, the next Tab reaches
a jump to the first inactive link or printing disclosure. The jump leaves the search
address and browser history alone.
