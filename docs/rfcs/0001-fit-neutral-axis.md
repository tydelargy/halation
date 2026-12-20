# RFC 0001: Fit the print so neutrals stay neutral across the ramp

**Status.** Proposed. Not built.

## Problem

A `Film` is balanced so that a 0.18 gray prints neutral. That fixes one point on
the tone scale. Away from it, a gray ramp drifts (measured on `neutral`):

```
stops   R      G      B     G/R   G/B
 -4   0.010  0.009  0.007   0.87  1.28
 -2   0.029  0.025  0.023   0.87  1.10
  0   0.170  0.175  0.178   1.03  0.98
 +2   0.550  0.607  0.590   1.10  1.03
 +4   0.762  0.810  0.784   1.06  1.03
```

Shadows lean warm and highlights lean green. A little of this is the character of
real film. This much is a flaw, because it tints white skies and black shadows.

## Cause

The three paper layers share one curve shape, but the negative's dyes overlap,
so the same gray step produces different densities in the three layers. Fixing
only the exposure at one point cannot flatten the whole ramp.

## Proposal

At build time, after the mid-gray calibration, solve for a small per-layer
correction on the **paper curves** (for example `gamma` and `mid_log_exposure`
for each layer) that minimises the colour of a gray ramp from -5 to +4 stops,
weighted toward the middle. It runs once per `Film::new`, on 10 to 15 sample
points, so it costs nothing at render time.

Add a stock field to control how much correction is applied, because some drift is
wanted. At 0 the behaviour is today's. At 1 the ramp is neutral.

## Alternatives

* **Fit the negative curves instead.** Rejected: those are the stock's identity,
  and the editor edits them.
* **A 3x3 matrix after the print.** Rejected: it fixes the ramp by adding a
  non-physical step, and it would shift saturated colours.
* **Leave it.** The drift is mild and the editor's printer lights correct it by
  hand, but only for one end of the scale at a time.

## Test

A gray ramp from -4 to +4 stops has every channel within 3 % of the others, at
correction 1. At correction 0 the output is bit-identical to today's.
