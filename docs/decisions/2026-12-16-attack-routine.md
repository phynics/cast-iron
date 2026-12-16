---
title: "Attack routine worksheet rules and state"
date: 2026-12-16
status: current
superseded_by: []
issues: [812]
prs: []
area: ui
---

# Attack routine worksheet rules and state

The attack worksheet takes the player's declared routine, weapon profiles and effects. It computes
rolls and damage contributions without tracking turns or determining feat or action legality. The
reader owns the session in memory so installed rule links can open in place and Back can return to
the worksheet. Reload starts with an empty worksheet. A profile draft is local to its modal and
only Save affects the routine. Removing a profile leaves its assignments visible as gaps.

Roll identity follows the source within a routine. Starting a routine for the first time carries
over the current hand assignments. Subsequent visits recover that routine's assignments and grip.
An explicitly chosen profile or use on a roll stays attached to that source when attacks are
inserted. Restore assignments discards those overrides. Clear turn removes combat options, named
modifiers, and named extra rolls while preserving setup and standard roll assignments.

The pinned Core Rulebook provides the primary and off-hand chains, weapon ability defaults, feat
steps, fighting defensively and the opportunity attack. The Bestiary defines secondary natural
attacks, Pathfinder Unchained describes its own flurry and ki strike, and Ultimate Magic defines
Spell Combat and Spellstrike. The worksheet links to the installed rules. The
[Paizo Core Rulebook FAQ](https://paizo.com/paizo/faq/v5748nruor1fm) confirms that Shield Master
waives the applicable two-weapon penalty and that original flurry's improved BAB determines
both Power Attack and Combat Expertise in original flurry. The FAQ entry is “Monk: How does
a monk's improved BAB when flurrying interact with feats like Power Attack and Combat Expertise,
which have different effects depending on your BAB?” (July 2011). The flurry sequence and the
Combat Expertise dodge bonus use the improved BAB. The separate opportunity line uses normal BAB
for both feats and carries the declared defensive adjustments.

The user chose full default STR for a two-handed monk weapon in either flurry and the +3 Power
Attack damage multiplier per step. The two contributions can be inspected independently. Original
flurry fixes the default STR term across all its attacks. Pathfinder Unchained explicitly grants
full STR to unarmed strikes. The profile scaling override can express the ordinary two-handed STR
bonus for a monk weapon in Unchained.

Manyshot doubles damage only if the opening roll of a full attack fires a bow or composite bow.
An opening melee attack, thrown weapon, crossbow, sling, or other projectile makes it unavailable.
Players mark precision damage once per roll so the second arrow receives only per-hit damage. Rapid Shot
adds a ranged roll and applies its penalty across the sequence. The player resolves loading,
range, available hands and limbs, other feat prerequisites and situational exceptions.
