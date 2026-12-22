---
title: "An entry that is identical to another one inherits its trades"
date: 2026-12-22
status: current
superseded_by: []
issues: [540]
prs: []
area: corpus
---

# An entry that is identical to another one inherits its trades, 2026-12-22

Divine Anthology p. 20 prints two paladin oaths by reference. The Oath of the Mendevian Crusade "is
identical to the oath against fiends except as noted here", and the Oath against the Whispering Way
is identical to the oath against undeath. The printed prose of these entries holds only what differs.

Owner ruling 67 on #540 says that an oath stores its trades as an archetype does. Both oaths replace
features through the oath they refer to, such as a mercy. Their own text does not state those trades,
so the drift check reported them. Removing them would hide what a paladin gives up.

The owner decided on 2026-12-22 that the check accepts such a trade. The rule is narrow on purpose:

- The opening text must say "This oath is identical to" (or another single noun), directly followed by
  the link. "Works like", "functions as" and "Its code of conduct is identical to" compare one part and
  name no parent.
- The rule applies to an entry with `features`. The import rows of an unconverted entry state its
  trades themselves.
- The linked entry must have the same kind and store the same trade: the same op and the same resolved
  feature with its levels. The printed names may differ ("9th-level mercy" and "The mercy gained at 9th
  level").
- The rule covers only a trade without `by`. A trade that the entry's own feature prints keeps the
  existing check, and a trade that the parent does not store is still drift.
- The check follows one link. It does not follow the parent's own reference, and an entry that links
  itself, or a parent that links back, proves nothing.

The check does not ask for the opposite: a parent's trade that the entry lacks is not reported,
because "except as noted here" may cancel it.

The Whispering Way oath also prints "This ability replaces aura of resolve instead of aura of life."
The trade reader now skips the name after "instead of", because it is not traded. A further trade in the
same sentence is still read.
