---
title: "Measure WASM without a ceiling during early v2 development"
date: 2026-12-30
status: current
superseded_by: []
issues: [1407]
prs: []
area: releases
---

# Measure WASM without a ceiling during early v2 development

The owner expects substantial feature growth on the v2 integration branch. During this phase,
record the WASM size without requiring a budget increase for each feature. Keep both library
limits and the check for exactly one WASM binary. Reassess the measured size and set a numeric
ceiling before taking this policy into a release.
