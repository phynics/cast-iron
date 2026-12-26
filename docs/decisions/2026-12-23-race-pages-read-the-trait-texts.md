---
title: "Race pages read the trait texts, and a long contents list drops its deepest levels"
date: 2026-12-23
status: partly-superseded
superseded_by: ["2026-12-25-race-page-is-the-printed-page-with-an-index", "2026-12-26-alternate-racial-traits-in-a-cart"]
issues: [985]
prs: []
area: ui
---

# Race pages read the trait texts, and a long contents list drops its deepest levels, 2026-12-23

- **The trait entry stays the only copy.** Seven core races print their standard racial traits as a list of links. The race page adds each text from the trait's own entry when it opens (`views/race_traits.rs`), so the corpus holds no second copy and an edit to a trait reaches both pages.
- **The texts come after the first paint.** They need one or two more shards. The page starts to read them after its first frame. A page that opens at an anchor or returns by Back reads the shards first, because the texts stand above most targets and would move them.
- **`Replaces …` comes from the printed sentence.** The corpus has no typed field for what an alternate racial trait replaces, but most of them end with `This racial trait replaces …`. The app shows that sentence's own words. It does not resolve them to standard traits, and a trait without the sentence has no line.
- **The alternate traits stay grouped by book.** A trait that two books print is two entries with their own text, so it keeps a row in each group. The trait's page links its other printings.
- **`On this page` shows at most 80 headings where it can.** The number keeps every level on all race pages and on most rules articles, and cuts the lists of 100 to 240 links. The cut is by whole heading level, not by group, so that the list never shows some subheadings and hides their neighbours.
